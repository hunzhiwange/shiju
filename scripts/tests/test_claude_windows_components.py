"""Offline coverage for Claude's official lock and production component recipe."""

import base64
import copy
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(0, str(ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"))
from acp_windows import claude
import verify_acp_windows as verifier
import windows_components

SPEC = importlib.util.spec_from_file_location(
    "claude_freeze_tests", ROOT / "patches/acp-model-source/claude/freeze_windows.py")
freeze = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(freeze)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def npm_package(name="fixture", version="1.0.0"):
    metadata = {"name": name, "version": version, "license": "MIT",
                "scripts": {"postinstall": "must-never-run"}}
    files = {"package.json": json.dumps(metadata).encode(), "dist/index.js": b"// fixed fixture\n"}
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for path, payload in files.items():
            member = tarfile.TarInfo("package/" + path)
            member.size = len(payload)
            archive.addfile(member, io.BytesIO(payload))
    data = gzip.compress(stream.getvalue())
    record = {"version": version, "integrity": "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()}
    return data, record, files


class ClaudeWindowsComponentsTests(unittest.TestCase):
    def test_official_lock_preserves_nested_sdk_and_only_native_engine(self):
        lock = freeze.read_lock()
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                selected, excluded, edges = freeze.closure(lock, architecture)
                sdk = "node_modules/" + freeze.SDK
                nested = sdk + "/node_modules/@anthropic-ai/sdk"
                engine = f"node_modules/{freeze.SDK}-win32-{architecture}"
                self.assertIn(nested, selected)
                self.assertEqual(lock["packages"][nested]["version"], "0.81.0")
                self.assertEqual(edges[sdk]["@anthropic-ai/sdk"], nested)
                self.assertNotIn("node_modules/@anthropic-ai/sdk", selected)  # development-only 0.89.0
                self.assertIn(engine, selected)
                self.assertEqual(len(excluded), 7)
                self.assertTrue(all(path != engine for path in excluded))
                self.assertTrue(all(not lock["packages"][path].get("dev") for path in selected))

    def test_missing_or_dev_runtime_edge_is_rejected_without_dynamic_resolution(self):
        for change in ("missing", "dev"):
            lock = copy.deepcopy(freeze.read_lock())
            sdk = lock["packages"]["node_modules/" + freeze.SDK]
            if change == "missing":
                sdk["dependencies"]["unlocked-fixture"] = "^1.0.0"
            else:
                lock["packages"]["node_modules/@agentclientprotocol/sdk"]["dev"] = True
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "missing locked|dev/link"):
                freeze.closure(lock, "x64")

    def test_official_recipe_has_complete_outputs_and_keeps_sources_closed(self):
        for architecture in ("x64", "arm64"):
            target = claude.production_contract(verifier, architecture)
            self.assertEqual(len(target["components"]), 101)
            self.assertEqual(len(target["files"]), 4942)
            self.assertFalse(target["cli_local"])
            self.assertFalse(target["session_model"])
            self.assertEqual(target["args"], [])
            self.assertEqual(target["files"][freeze.ENTRY], target["candidate"]["effort"]["adapter"]["files"]["dist/index.js"])

    def test_recipe_rejects_missing_dependency_path_tree_drift_and_opened_model_gate(self):
        baseline = json.loads((ROOT / claude.CONTRACT).read_text(encoding="utf-8"))
        for mutation in ("dependency", "tree", "gate", "entry"):
            contract = copy.deepcopy(baseline)
            target = contract["x86_64"]
            if mutation == "dependency":
                target["components"].pop()
            elif mutation == "tree":
                target["files"][freeze.ENTRY] = "0" * 64
            elif mutation == "gate":
                target["session_model"] = True
            else:
                target["args"] = ["--inspect"]
            with self.subTest(mutation=mutation), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                path = root / claude.CONTRACT
                path.parent.mkdir(parents=True)
                path.write_text(json.dumps(contract), encoding="utf-8")
                assets = root / "patches/acp-model-source/claude"
                assets.mkdir(parents=True)
                for name in ("freeze_windows.py", "windows-upstream-package-lock.json"):
                    (assets / name).write_bytes((freeze.ASSETS / name).read_bytes())
                with self.assertRaises(verifier.Failure):
                    claude.production_contract(SimpleNamespace(ROOT=root, check=verifier.check), "x64")

    def test_archive_identity_and_lock_metadata_are_required(self):
        data, record, _ = npm_package()
        files, _, metadata = freeze.inspect_npm(data, record, "fixture")
        self.assertEqual(metadata["name"], "fixture")
        self.assertIn("dist/index.js", files)
        for altered, pattern in ((dict(record, integrity="sha512-invalid"), "integrity"),
                                 (dict(record, version="2.0.0"), "identity"),
                                 (dict(record, dependencies={"unexpected": "*"}), "declaration")):
            with self.subTest(pattern=pattern), self.assertRaisesRegex(ValueError, pattern):
                freeze.inspect_npm(data, altered, "fixture")

    def test_installed_identity_rejects_extra_args_tamper_and_unlisted_dependency(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            (root / "node.exe").write_bytes(b"node fixture")
            entry = root / freeze.ENTRY
            entry.parent.mkdir(parents=True)
            entry.write_bytes(b"adapter fixture")
            target = {"script": freeze.ENTRY, "files": {"node.exe": digest(b"node fixture"),
                                                        freeze.ENTRY: digest(b"adapter fixture")}}
            default = {"command": str(root / "node.exe"), "args": [str(entry)]}
            with patch.object(verifier, "pe_architecture", return_value="arm64"):
                self.assertEqual(claude.verify_installed_runtime(default, target, "arm64", verifier), root)
                with self.assertRaisesRegex(verifier.Failure, "launch_identity"):
                    claude.verify_installed_runtime(dict(default, args=[str(entry), "--inspect"]), target, "arm64", verifier)
                entry.write_bytes(b"changed fixture")
                with self.assertRaisesRegex(verifier.Failure, "file_mismatch"):
                    claude.verify_installed_runtime(default, target, "arm64", verifier)
                entry.write_bytes(b"adapter fixture")
                (root / "node_modules/unreviewed.js").write_bytes(b"extra")
                with self.assertRaisesRegex(verifier.Failure, "file_mismatch"):
                    claude.verify_installed_runtime(default, target, "arm64", verifier)

    def test_production_installer_assembles_node_and_npm_without_lifecycle_execution(self):
        data, record, original = npm_package(freeze.ADAPTER, "0.31.0")
        files, unpacked, _ = freeze.inspect_npm(data, record, freeze.ADAPTER)
        prefix = "node_modules/" + freeze.ADAPTER
        node = b"fixed interpreter fixture"
        payloads = {"https://nodejs.org/fixture/node.exe": node,
                    "https://registry.npmjs.org/fixture.tgz": data}
        components = [
            {"format": "raw", "url": "https://nodejs.org/fixture/node.exe", "size": len(node),
             "sha256": digest(node), "files": {"node.exe": {"size": len(node), "sha256": digest(node)}}},
            {"format": "npm_tgz", "url": "https://registry.npmjs.org/fixture.tgz", "size": len(data),
             "sha256": digest(data), "prefix": prefix, "files": files, "unpacked_size": unpacked},
        ]
        expected = {"node.exe": digest(node), **{f"{prefix}/{name}": item["sha256"] for name, item in files.items()}}
        contract = {"archive_format": "components", "components": components, "files": expected}
        opener = Mock()
        opener.open.side_effect = lambda url, **_: io.BytesIO(payloads[url])
        def copy_download(source, output, size):
            payload = source.read()
            self.assertEqual(len(payload), size)
            output.write(payload)
        with tempfile.TemporaryDirectory() as temporary, patch("subprocess.run", side_effect=AssertionError("no execution")):
            root = Path(temporary)
            assets, runtime = root / "assets", root / "runtime"
            assets.mkdir()
            windows_components.install(contract, assets, runtime, opener, copy_download)
            self.assertEqual({path.relative_to(runtime).as_posix(): digest(path.read_bytes())
                              for path in runtime.rglob("*") if path.is_file()}, expected)
            self.assertEqual((runtime / prefix / "package.json").read_bytes(), original["package.json"])
            self.assertFalse(list(assets.glob("component-*")))
