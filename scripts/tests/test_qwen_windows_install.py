"""Qwen's production ZIP boundary and full Node/script discovery contract."""

import ast
import copy
import hashlib
import io
import json
from pathlib import Path
import shutil
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import qwen
import verify_acp_windows as verifier


def digest(data):
    return hashlib.sha256(data).hexdigest()


def pe(dll=False):
    data = bytearray(208)
    data[:2] = b"MZ"
    struct.pack_into("<I4sH", data, 60, 64, b"PE\0\0", 0x8664)
    struct.pack_into("<HHH", data, 84, 112, 0x2002 if dll else 2, 0x20B)
    return bytes(data)


def reviewed():
    return json.loads((verifier.ROOT / qwen.CONTRACT).read_text(encoding="utf-8"))["x86_64"]


def fixture():
    target = reviewed()
    files = {
        target["bin"]: pe(), target["script"]: b"// ACP fixture\n",
        "qwen-code/lib/chunks/chunk-CW2OXNKS.js": b"// routing fixture\n",
        "qwen-code/lib/node_modules/@lydell/node-pty-win32-x64/"
        "prebuilds/win32-x64/conpty.node": pe(dll=True),
    }
    target.pop("original", None)
    target.pop("patch_sha256", None)
    target["files"] = {name: digest(data) for name, data in files.items()}
    target["candidate"]["runtime_selection"]["files"] = len(files)
    for key in ("bin", "script"):
        name = target[key]
        target["candidate"]["standalone"]["members"][name] = target["files"][name]
    return target, files


class QwenWindowsInstallTests(unittest.TestCase):
    def test_stock_runtime_closure_and_model_sources_have_separate_gates(self):
        contract = json.loads((verifier.ROOT / qwen.CONTRACT).read_text(encoding="utf-8"))
        target = contract["x86_64"]
        qwen.production_contract(target, verifier.check)
        self.assertEqual(len(target["files"]), 1418)
        for path in (
            "qwen-code/lib/cli.js", "qwen-code/lib/package.json",
            "qwen-code/lib/execution-worker.js", "qwen-code/lib/glob-search-worker.js",
            "qwen-code/lib/node_modules/@lydell/node-pty/index.js",
            "qwen-code/lib/vendor/ripgrep/x64-win32/rg.exe",
            "qwen-code/node/LICENSE", "qwen-code/lib/LICENSE",
        ):
            self.assertIn(path, target["files"])
        self.assertEqual(target["candidate"]["runtime_selection"]["excluded_optional_packages"],
                         ["@qwen-code/audio-capture"])
        self.assertFalse(any(name.startswith("qwen-code/node/node_modules/")
                             or name.startswith("qwen-code/bin/") for name in target["files"]))
        self.assertEqual(contract["aarch64"]["status"], "pending")
        self.assertFalse(target["cli_local"] or target["session_model"])
        self.assertEqual(len(target["original"]), 5)
        self.assertEqual(target["files"][target["script"]],
                         target["candidate"]["patch"]["reference_outputs"]["cli-entry.js"])
        self.assertNotEqual(target["files"][target["script"]], target["original"][target["script"]])
        for key in ("cli_local", "session_model"):
            modified = copy.deepcopy(target)
            modified[key] = True
            with self.assertRaisesRegex(verifier.Failure, "^qwen_production_contract_mismatch$"):
                qwen.production_contract(modified, verifier.check)

    def test_production_zip_installer_extracts_only_fixed_files_and_rejects_bad_script(self):
        source = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/install.py"
        tree = ast.parse(source.read_text(encoding="utf-8"))
        functions = ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                    and node.name in {"digest", "check_files", "install_windows_native", "extract_reviewed_windows_zip"}],
                               type_ignores=[])
        for corrupt in (False, True):
            with self.subTest(corrupt=corrupt), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                assets, runtime = root / "assets", root / "Qwen 中文 runtime"
                assets.mkdir()
                target, files = fixture()
                archive = io.BytesIO()
                with zipfile.ZipFile(archive, "w") as output:
                    for name, data in files.items():
                        output.writestr(name, b"wrong script" if corrupt and name == target["script"] else data)
                    output.writestr("qwen-code/node/npx.cmd", b"unreviewed launcher")
                target["archive_sha256"] = digest(archive.getvalue())
                manifest = {"key": "qwen", "x86_64": target}
                (assets / "contract.json").write_text(json.dumps(manifest), encoding="utf-8")
                (assets / "reviewed.patch").write_bytes(b"")
                namespace = {"assets": assets, "runtime": runtime, "agent": "qwen",
                             "os": SimpleNamespace(name="nt"), "json": json,
                             "hashlib": hashlib, "shutil": shutil, "urllib": urllib,
                             "copy_download": lambda response, output, size: output.write(response.read())}
                exec(compile(functions, str(source), "exec"), namespace)
                opener = Mock()
                opener.open.return_value = io.BytesIO(archive.getvalue())
                with patch("urllib.request.build_opener", return_value=opener):
                    if corrupt:
                        with self.assertRaisesRegex(RuntimeError, "checksum mismatch"):
                            namespace["install_windows_native"]("x86_64")
                    else:
                        namespace["install_windows_native"]("x86_64")
                        self.assertEqual({p.relative_to(runtime).as_posix() for p in runtime.rglob("*")
                                          if p.is_file()}, set(files))
                        for name, data in files.items():
                            self.assertEqual((runtime / name).read_bytes(), data)

    def test_installed_tree_requires_all_dependencies_and_rejects_unpinned_files(self):
        target, files = fixture()
        with tempfile.TemporaryDirectory() as directory:
            runtime = Path(directory).resolve()
            for name, data in files.items():
                path = runtime / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            qwen.verify_installed_tree(runtime, target, verifier)
            chunk = runtime / "qwen-code/lib/chunks/chunk-CW2OXNKS.js"
            chunk.write_bytes(b"modified")
            with self.assertRaisesRegex(verifier.Failure, "^qwen_installed_digest_mismatch$"):
                qwen.verify_installed_tree(runtime, target, verifier)
            chunk.unlink()
            with self.assertRaisesRegex(verifier.Failure, "^qwen_installed_file_missing$"):
                qwen.verify_installed_tree(runtime, target, verifier)
            chunk.write_bytes(files[chunk.relative_to(runtime).as_posix()])
            (runtime / "unreviewed.js").write_bytes(b"extra")
            with self.assertRaisesRegex(verifier.Failure, "^qwen_installed_unreviewed_file$"):
                qwen.verify_installed_tree(runtime, target, verifier)

    def test_discovery_requires_absolute_node_script_and_exact_argument_order(self):
        target = reviewed()
        with tempfile.TemporaryDirectory() as directory:
            runtime = Path(directory).resolve()
            spec = {"command": str(runtime / target["bin"]),
                    "args": [str(runtime / target["script"]), *target["args"]]}
            context = SimpleNamespace(request=Mock(side_effect=[json.dumps({"qwen": spec}),
                                                               '{"qwen":true}']))
            qwen.require_discovery(context, verifier.check, runtime, target)
            for changed in (
                {**spec, "command": "node.exe"},
                {**spec, "args": [target["script"], *target["args"]]},
                {**spec, "args": list(reversed(spec["args"]))},
                {**spec, "args": [*spec["args"], "--resume", "foreign-session"]},
            ):
                context.request = Mock(side_effect=[json.dumps({"qwen": changed}), '{"qwen":true}'])
                with self.assertRaisesRegex(verifier.Failure, "^qwen_installed_entry_mismatch$"):
                    qwen.require_discovery(context, verifier.check, runtime, target)

    def test_x64_dispatch_installs_before_reporting_the_model_launch_blocker(self):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = "x64"
        with patch.object(qwen, "inspect_candidate", return_value=({}, None)), \
                patch.object(qwen, "verify_installation") as install, \
                patch.object(qwen, "verify_model_gates") as gates, \
                patch.object(qwen, "verify_gateway_gates") as pending:
            with self.assertRaisesRegex(verifier.Failure, f"^{qwen.X64_BLOCKER}$"):
                qwen.run(context)
        install.assert_called_once()
        gates.assert_called_once_with(context, verifier.check)
        pending.assert_not_called()

    def test_x64_install_flow_checks_cold_idempotent_and_tampered_dependencies(self):
        target, files = fixture()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            context = verifier.Context.__new__(verifier.Context)
            context.root, context.env = root, {"VIBEWINDOW_CONFIG_DIR": str(root / "private")}
            context.url, context.token, context._report = "http://unused", "fixture", {}
            runtime = root / "private/acp-runtime/windows" / f"qwen-{qwen.VERSION}-x86_64"

            def intact():
                return runtime.exists() and all((runtime / name).read_bytes() == data
                                                for name, data in files.items())

            def request(route):
                if route == qwen.INSTALL:
                    return '{"supported":true,"commands":[]}'
                if route == qwen.INSTALLED:
                    return json.dumps({"qwen": intact()})
                self.assertEqual(route, qwen.DEFAULTS)
                spec = {"command": str(runtime / target["bin"]),
                        "args": [str(runtime / target["script"]), *target["args"]]} if intact() else {"command": "", "args": []}
                return json.dumps({"qwen": spec})

            def install(*args, **kwargs):
                if not runtime.exists():
                    for name, data in files.items():
                        path = runtime / name
                        path.parent.mkdir(parents=True, exist_ok=True)
                        path.write_bytes(data)
                    result = {"success": True, "steps": ["发布托管运行时"]}
                else:
                    result = {"success": intact(), "steps": [],
                              "message": "Windows ACP artifact checksum mismatch"}
                return json.dumps(result)

            context.request = Mock(side_effect=request)
            with patch.object(verifier, "http_body", side_effect=install) as install_call:
                qwen.verify_installation(context, verifier, target)
            self.assertEqual(install_call.call_count, 5)
            self.assertTrue(intact())
            self.assertEqual(context._report["qwen_install"]["tamper_rejected"],
                             ["script", "chunk", "native_helper"])


if __name__ == "__main__":
    unittest.main()
