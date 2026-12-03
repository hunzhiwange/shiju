"""CodeBuddy recipes use the production installer and fixed native search bytes."""

import ast
import copy
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import shutil
import struct
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import codebuddy_install, codebuddy_recipe as recipe
import verify_acp_windows as verifier

RUNTIME = verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
CONTRACT = RUNTIME / "windows/codebuddy.json"


def npm(files):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w") as archive:
        for name, data in files.items():
            member = tarfile.TarInfo("package/" + name)
            member.size = len(data)
            archive.addfile(member, io.BytesIO(data))
    return gzip.compress(stream.getvalue(), mtime=0)


def image(machine):
    data = bytearray(128)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 64)
    data[64:68] = b"PE\0\0"
    struct.pack_into("<H", data, 68, machine)
    return bytes(data)


class CodeBuddyWindowsComponentsTests(unittest.TestCase):
    def test_real_recipes_close_all_dependencies_and_keep_models_gated(self):
        contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
        for arch, key in (("x64", "x86_64"), ("arm64", "aarch64")):
            target = contract[key]
            codebuddy_install.production_contract(target, arch, verifier.check)
            packages = target["recipe"]["packages"]
            self.assertEqual(packages[recipe.PACKAGE]["version"], "2.179.3")
            self.assertEqual(packages["@agentclientprotocol/sdk"]["version"], "1.9.0")
            self.assertEqual(packages["@openai/agents-core"]["version"], "0.20.0")
            for package in packages.values():
                required = set(package["dependencies"]) | (set(package["peer_dependencies"])
                            - set(package["optional_peers"]))
                self.assertFalse(required - packages.keys())
            self.assertIn(recipe.PREFIX + f"bin/native/win32-{arch}/job-object.node", target["files"])
            self.assertIn(recipe.PREFIX + "bin/no-orphans.cjs", target["files"])
            launcher = target["archive_components"][next(
                i for i, row in enumerate(target["archive_components"])
                if "codebuddy-code-2.179.3.tgz" in row["archive_url"])]
            self.assertEqual(launcher["members"]["package/bin/codebuddy"], recipe.SCRIPT)
            # The bootstrap bytes, dirname and Windows Job join are unmodified.
            self.assertEqual(target["files"][recipe.SCRIPT],
                             "c8f736a33584a55d9d4c4cf5ac9785f582c5025e384034c73fb4a840901f2907")
            self.assertFalse(target["cli_local"])
            self.assertFalse(target["session_model"])

    def test_arm64_search_replaces_only_the_stock_executable_path(self):
        target = json.loads(CONTRACT.read_text(encoding="utf-8"))["aarch64"]
        self.assertEqual(target["files"][recipe.SEARCH],
                         "0015ba7dfb2d8b62c39332d64e50c6e85f75230125e10c50a950ed14995c79bf")
        self.assertEqual(set(target["recipe"]["native_files"].values()), {"0xaa64"})
        self.assertIn("node_modules/@vscode/ripgrep-win32-arm64/LICENSE", target["files"])
        self.assertNotIn(recipe.PREFIX + "vendor/ripgrep/x64-win32/ripgrep.node", target["files"])
        self.assertFalse(recipe.main_member("vendor/ripgrep/x64-win32/rg.exe", "arm64"))
        self.assertFalse(recipe.main_member("vendor/genie-trash/win32-x64.exe", "arm64"))
        self.assertNotIn("@tencent-ai/sandbox-cli-win32-x64", target["recipe"]["packages"])
        for change in ("source", "machine", "overlap", "model"):
            altered = copy.deepcopy(target)
            if change == "source":
                altered["archive_components"][-1]["archive_sha256"] = "0" * 64
            elif change == "machine":
                altered["recipe"]["native_files"][recipe.SEARCH] = "0x8664"
            elif change == "overlap":
                altered["archive_components"].append(altered["archive_components"][0])
            else:
                altered["session_model"] = True
            with self.subTest(change=change), self.assertRaises(verifier.Failure):
                codebuddy_install.production_contract(altered, "arm64", verifier.check)

    def test_production_installer_composes_stock_launcher_and_native_search_without_execution(self):
        source = RUNTIME / "install.py"
        tree = ast.parse(source.read_text(encoding="utf-8"))
        functions = ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                    and node.name in {"digest", "check_files", "install_windows_native",
                                                      "extract_reviewed_windows_zip"}], type_ignores=[])
        spec = importlib.util.spec_from_file_location("codebuddy_test_components", RUNTIME / "windows_archive_components.py")
        components = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(components)
        for machine, architecture in ((0x8664, "x86_64"), (0xaa64, "aarch64")):
            for corrupt in (False, True):
                with self.subTest(machine=machine, corrupt=corrupt), tempfile.TemporaryDirectory() as temporary:
                    root = Path(temporary)
                    assets, runtime = root / "assets", root / "CodeBuddy 中文 runtime"
                    assets.mkdir()
                    primary = io.BytesIO()
                    node = "node/node.exe"
                    with zipfile.ZipFile(primary, "w") as archive:
                        archive.writestr(node, image(machine))
                        archive.writestr("npx.cmd", b"never install")
                    stock = npm({"bin/codebuddy": b"// bootstrap fixture\n"})
                    search = npm({"bin/rg.exe": image(machine)})
                    files = {node: recipe.sha(image(machine)), recipe.SCRIPT: recipe.sha(b"// bootstrap fixture\n"),
                             recipe.SEARCH: recipe.sha(image(machine))}
                    target = {"status": "reviewed", "layout": "standalone", "archive_format": "zip",
                              "archive_url": "https://example.invalid/node.zip", "archive_sha256": recipe.sha(primary.getvalue()),
                              "bin": node, "script": recipe.SCRIPT, "files": files, "archive_components": []}
                    for name, data, member, output in (("stock", stock, "bin/codebuddy", recipe.SCRIPT),
                                                       ("search", search, "bin/rg.exe", recipe.SEARCH)):
                        target["archive_components"].append({
                            "archive_url": f"https://example.invalid/{name}.tgz", "archive_size": len(data),
                            "archive_sha256": recipe.sha(data), "archive_format": "tar_gz",
                            "members": {"package/" + member: output}})
                    (assets / "contract.json").write_text(json.dumps({"key": "codebuddy", architecture: target}), encoding="utf-8")
                    (assets / "reviewed.patch").write_bytes(b"")
                    namespace = {"assets": assets, "runtime": runtime, "agent": "codebuddy", "os": SimpleNamespace(name="nt"),
                                 "sys": sys, "json": json, "hashlib": hashlib, "shutil": shutil, "urllib": urllib,
                                 "copy_download": lambda response, output, size: output.write(response.read())}
                    exec(compile(functions, str(source), "exec"), namespace)
                    opener = Mock()
                    opener.open.side_effect = [io.BytesIO(primary.getvalue()), io.BytesIO(stock),
                                               io.BytesIO(b"corrupt" if corrupt else search)]
                    with patch("urllib.request.build_opener", return_value=opener), \
                            patch.dict(sys.modules, {"windows_archive_components": components}), \
                            patch.object(sys, "path", list(sys.path)), \
                            patch("subprocess.run", side_effect=AssertionError("supplier execution")):
                        if corrupt:
                            with self.assertRaisesRegex(RuntimeError, "component checksum or size"):
                                namespace["install_windows_native"](architecture)
                        else:
                            namespace["install_windows_native"](architecture)
                            self.assertEqual({p.relative_to(runtime).as_posix(): recipe.sha(p.read_bytes())
                                              for p in runtime.rglob("*") if p.is_file()}, files)
                            self.assertEqual(recipe.machine((runtime / recipe.SEARCH).read_bytes()), machine)


if __name__ == "__main__":
    unittest.main()
