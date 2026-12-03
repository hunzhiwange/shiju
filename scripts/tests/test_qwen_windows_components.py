"""Qwen ARM64 uses the real production archive installer without supplier execution."""

import ast
import copy
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import shutil
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import qwen, qwen_components
import verify_acp_windows as verifier

RUNTIME = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def npm(files):
    data = io.BytesIO()
    with tarfile.open(fileobj=data, mode="w") as archive:
        for name, payload in files.items():
            member = tarfile.TarInfo("package/" + name)
            member.size = len(payload)
            archive.addfile(member, io.BytesIO(payload))
    return gzip.compress(data.getvalue(), mtime=0)


class QwenWindowsComponentsTests(unittest.TestCase):
    def test_real_arm64_recipe_pins_node_conpty_search_and_the_exact_output_union(self):
        manifest = json.loads((verifier.ROOT / qwen.CONTRACT).read_text(encoding="utf-8"))
        target = manifest["aarch64"]
        qwen_components.production_contract(target, verifier.check)
        self.assertEqual(len(target["archive_components"]), 4)
        self.assertEqual(len(target["files"]), 1403)
        self.assertEqual(target["archive_url"],
                         "https://nodejs.org/dist/v22.23.4/node-v22.23.4-win-arm64.zip")
        self.assertTrue(target["cli_local"])
        self.assertFalse(target["session_model"])
        architecture = target["candidate"]["runtime_selection"]["native_files"]
        for file in (target["bin"], "qwen-code/lib/vendor/ripgrep/arm64-win32/rg.exe",
                     "qwen-code/lib/node_modules/@lydell/node-pty-win32-arm64/"
                     "prebuilds/win32-arm64/conpty.node"):
            self.assertEqual(architecture[file], "0xaa64")
        self.assertEqual(set(architecture.values()), {"0xaa64"})
        self.assertNotIn("qwen-code/lib/vendor/ripgrep/x64-win32/rg.exe", target["files"])
        self.assertFalse(any("/opentui-assets/" in name for name in target["files"]))
        for altered in ("cli_local", "session_model"):
            changed = copy.deepcopy(target)
            changed[altered] = not target[altered]
            with self.assertRaisesRegex(verifier.Failure, "qwen_arm64_component_contract_mismatch"):
                qwen_components.production_contract(changed, verifier.check)

    def test_shared_installer_composes_fixed_node_and_npm_members_and_rejects_bad_bytes(self):
        source = RUNTIME / "install.py"
        tree = ast.parse(source.read_text(encoding="utf-8"))
        functions = ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                    and node.name in {"digest", "check_files", "install_windows_native",
                                                      "extract_reviewed_windows_zip"}], type_ignores=[])
        spec = importlib.util.spec_from_file_location("qwen_test_components", RUNTIME / "windows_archive_components.py")
        components = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(components)
        for corrupt in (False, True):
            with self.subTest(corrupt=corrupt), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                assets, runtime = root / "assets", root / "Qwen 中文 runtime"
                assets.mkdir()
                node, script = "node-v22.23.4-win-arm64/node.exe", "qwen-code/lib/cli-entry.js"
                primary = io.BytesIO()
                with zipfile.ZipFile(primary, "w") as archive:
                    archive.writestr(node, b"pinned Node boundary")
                    archive.writestr("unreviewed/npx.cmd", b"do not install")
                package = npm({"cli-entry.js": b"// local-account fixture"})
                manifest = {"key": "qwen", "aarch64": {
                    "status": "reviewed", "layout": "standalone", "archive_format": "zip",
                    "archive_url": "https://example.invalid/node.zip", "archive_sha256": sha(primary.getvalue()),
                    "bin": node, "script": script,
                    "archive_components": [{"archive_url": "https://example.invalid/qwen.tgz",
                        "archive_sha256": sha(package), "archive_size": len(package),
                        "archive_format": "tar_gz", "members": {"package/cli-entry.js": script}}],
                    "files": {node: sha(b"pinned Node boundary"), script: sha(b"// local-account fixture")},
                }}
                (assets / "contract.json").write_text(json.dumps(manifest), encoding="utf-8")
                (assets / "reviewed.patch").write_bytes(b"")
                namespace = {"assets": assets, "runtime": runtime, "agent": "qwen",
                             "os": SimpleNamespace(name="nt"), "sys": sys, "json": json,
                             "hashlib": hashlib, "shutil": shutil, "urllib": urllib,
                             "copy_download": lambda response, output, size: output.write(response.read())}
                exec(compile(functions, str(source), "exec"), namespace)
                opener = Mock()
                opener.open.side_effect = [io.BytesIO(b"wrong archive" if corrupt else primary.getvalue()),
                                           io.BytesIO(package)]
                with patch("urllib.request.build_opener", return_value=opener), \
                        patch.dict(sys.modules, {"windows_archive_components": components}), \
                        patch.object(sys, "path", list(sys.path)):
                    if corrupt:
                        with self.assertRaisesRegex(RuntimeError, "archive checksum mismatch"):
                            namespace["install_windows_native"]("aarch64")
                    else:
                        namespace["install_windows_native"]("aarch64")
                        self.assertEqual((runtime / node).read_bytes(), b"pinned Node boundary")
                        self.assertEqual((runtime / script).read_bytes(), b"// local-account fixture")
                        self.assertEqual({p.relative_to(runtime).as_posix() for p in runtime.rglob("*") if p.is_file()},
                                         set(manifest["aarch64"]["files"]))

    def test_arm64_probe_checks_real_install_and_discovery_before_reporting_source_gate(self):
        context = verifier.Context.__new__(verifier.Context)
        context.architecture = "arm64"
        with patch.object(qwen, "inspect_candidate", return_value=({}, None)), \
                patch.object(qwen, "verify_installation") as install, \
                patch.object(qwen, "verify_model_gates") as gates:
            with self.assertRaisesRegex(verifier.Failure, "qwen_windows_arm64_session_launch_unavailable"):
                qwen.run(context)
        install.assert_called_once()
        gates.assert_called_once_with(context, verifier.check, managed=False, cli_local=True)


if __name__ == "__main__":
    unittest.main()
