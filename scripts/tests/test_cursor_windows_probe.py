"""Cover the Cursor Windows artifact checks and the gateway's fail-closed contract."""

from contextlib import contextmanager
import ast
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from types import SimpleNamespace
import urllib.request
from urllib.error import HTTPError
from zipfile import ZipFile, ZipInfo

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import cursor
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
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
    def test_production_zip_installer_consumes_each_reviewed_cursor_contract(self):
        # Load only the production installer functions, avoiding its CLI dispatcher.
        source = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/install.py"
        tree = ast.parse(source.read_text(encoding="utf-8"))
        functions = ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                    and node.name in {"digest", "check_files", "install_windows_native"}],
                               type_ignores=[])
        contracts = json.loads((verifier.ROOT / cursor.CONTRACT).read_text(encoding="utf-8"))
        for architecture, (arch, machine) in cursor.TARGETS.items():
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                assets = root / "assets"
                assets.mkdir()
                runtime = root / "Cursor 中文 runtime"
                target = contracts[arch]
                self.assertEqual(target["bin"], "dist-package/node.exe")
                self.assertEqual(target["script"], "dist-package/index.js")
                self.assertFalse(target["cli_local"] or target["session_model"])
                self.assertIn(cursor.BASH_BINDINGS[architecture], target["native_pe"])
                self.assertIn("dist-package/node_modules/@jsquash/webp/package.json", target["files"])
                files = {target["bin"]: pe(machine), target["script"]: b"// fixture",
                         "dist-package/node_modules/@jsquash/webp/package.json": b"{}",
                         "dist-package/rg.exe": pe(machine)}
                archive = root / "fixture.zip"
                pinned = candidate(archive, files)
                # Substitute only the downloaded boundary; preserve the real launch contract.
                manifest = json.loads(json.dumps(contracts))
                manifest[arch]["files"] = pinned["files"]
                manifest[arch]["archive_sha256"] = pinned["sha256"]
                (assets / "contract.json").write_text(json.dumps(manifest), encoding="utf-8")
                (assets / "reviewed.patch").write_bytes(b"")
                namespace = {"assets": assets, "runtime": runtime, "agent": cursor.AGENT,
                             "os": SimpleNamespace(name="nt"), "json": json,
                             "hashlib": hashlib, "shutil": __import__("shutil"),
                             "urllib": __import__("urllib"),
                             "copy_download": lambda response, output, size: output.write(response.read())}
                exec(compile(functions, str(source), "exec"), namespace)
                opener = Mock()
                opener.open.return_value = io.BytesIO(archive.read_bytes())
                with patch("urllib.request.build_opener", return_value=opener):
                    namespace["install_windows_native"](arch)
                for name, data in files.items():
                    self.assertEqual((runtime / name).read_bytes(), data)

    def test_install_probe_checks_absolute_script_and_idempotent_discovery(self):
        for architecture, (arch, machine) in cursor.TARGETS.items():
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                context = make_context(architecture, [])
                context.root = root
                context.env = {"VIBEWINDOW_CONFIG_DIR": str(root / "private")}
                runtime = root / "private/acp-runtime/windows" / f"cursor-{cursor.VERSION}-{arch}"
                files = {"dist-package/node.exe": pe(machine), "dist-package/index.js": b"// fixture",
                         "dist-package/addon.node": pe(machine, dll=True)}
                release = {"engine": "dist-package/node.exe", "entry": "dist-package/index.js",
                           "args": ["acp"], "sha256": "a" * 64,
                           "native_pe": [name for name in files if name.endswith((".exe", ".node"))],
                           "files": {name: digest(data) for name, data in files.items()}}
                calls = 0

                def request(route, method=None):
                    nonlocal calls
                    if route == cursor.INSTALL:
                        return json.dumps({"supported": True, "commands": []})
                    if route.endswith("?report=true"):
                        calls += 1
                        for name, data in files.items():
                            path = runtime / name
                            path.parent.mkdir(parents=True, exist_ok=True)
                            path.write_bytes(data)
                        return json.dumps({"success": True,
                                           "steps": ["发布托管运行时"] if calls == 1 else []})
                    if route.endswith("/installed"):
                        return json.dumps({cursor.AGENT: True})
                    self.assertTrue(route.endswith("/defaults"))
                    spec = {"command": str(runtime / release["engine"]),
                            "args": [str(runtime / release["entry"]), "acp"]} if calls else {
                                "command": "", "args": []}
                    return json.dumps({cursor.AGENT: spec})

                context.request.side_effect = request
                with patch.object(cursor, "verify_tamper_rejection") as tamper, \
                        patch.object(cursor, "check_stock_entry") as handshake:
                    cursor.verify_install(context, verifier, release)
                self.assertEqual(calls, 2)
                self.assertEqual(tamper.call_count, 3)
                handshake.assert_called_once_with(context, verifier, release, runtime,
                                                  root / "cursor-native-state")
                self.assertTrue(context._report["cursor_install"]["absolute_script"])

    def test_tamper_probe_restores_bytes_even_when_discovery_assertion_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "index.js"
            path.write_bytes(b"// reviewed")
            context = Mock(request=Mock(return_value=json.dumps({cursor.AGENT: True})))
            with self.assertRaisesRegex(verifier.Failure, "^cursor_tampered_install_discovered$"):
                cursor.verify_tamper_rejection(context, verifier.check, path)
            self.assertEqual(path.read_bytes(), b"// reviewed")

    def test_gateway_discovery_cannot_substitute_a_project_relative_script(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runtime = root / "acp-runtime/windows" / f"cursor-{cursor.VERSION}-x86_64"
            release = {"engine": "dist-package/node.exe", "entry": "dist-package/index.js",
                       "args": ["acp"]}
            context = make_context("x64", [
                json.dumps({"supported": True, "commands": []}),
                json.dumps({cursor.AGENT: {"command": "", "args": []}}),
                json.dumps({"success": True, "steps": ["发布托管运行时"]}),
                json.dumps({cursor.AGENT: {"command": str(runtime / release["engine"]),
                                         "args": [release["entry"], "acp"]}}),
            ])
            context.root = root
            context.env = {"VIBEWINDOW_CONFIG_DIR": str(root)}
            with patch.object(cursor, "verify_installed_tree"), self.assertRaisesRegex(
                verifier.Failure, "^cursor_gateway_script_identity_mismatch$",
            ):
                cursor.verify_install(context, verifier, release)

    def test_installed_extensions_require_target_machine_and_complete_file_set(self):
        with tempfile.TemporaryDirectory() as directory:
            runtime = Path(directory).resolve()
            name = "addon.node"
            path = runtime / name
            path.write_bytes(pe(0x8664, dll=True))
            release = {"native_pe": [name], "files": {name: digest(path.read_bytes())}}
            cursor.verify_installed_tree(verifier, runtime, release, 0x8664)
            with self.assertRaisesRegex(verifier.Failure, "^cursor_archive_wrong_architecture$"):
                cursor.verify_installed_tree(verifier, runtime, release, 0xAA64)
            (runtime / "extra.js").write_bytes(b"unreviewed")
            with self.assertRaisesRegex(verifier.Failure, "^cursor_installed_file_set_mismatch$"):
                cursor.verify_installed_tree(verifier, runtime, release, 0x8664)

    def test_reviewed_install_keeps_both_sources_gated_and_reports_new_blocker(self):
        for architecture in cursor.TARGETS:
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True), \
                    patch.object(cursor, "verify_install") as install:
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{cursor.BLOCKER}$"):
                    cursor.run(context)
                self.assertFalse(context._report["cursor_candidate"]["archive_checked"])
                install.assert_called_once()
                self.assertEqual(context.request.call_count, 3)
                for call, source in zip(context.request.call_args_list[-2:], cursor.SOURCES):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = "cursor-fixture/cursor-windows"
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": cursor.AGENT, "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_source_acceptance_without_vendor_evidence(self):
        for index, response, category in (
            (1, "{}", "cursor_cli_local_not_rejected"),
            (2, "{}", "cursor_session_model_not_rejected"),
        ):
            with self.subTest(category=category), patch.dict("os.environ", {}, clear=True), \
                    patch.object(cursor, "verify_install"):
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
