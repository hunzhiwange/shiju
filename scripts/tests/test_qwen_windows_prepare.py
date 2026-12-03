import ast
import hashlib
import importlib.util
import io
import json
import re
from pathlib import Path
import tempfile
import tarfile
import unittest
from unittest.mock import patch
import zipfile


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "prepare_qwen_windows", ROOT / "patches/acp-model-source/qwen/prepare_windows.py")
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)


def digest(data):
    return hashlib.sha256(data).hexdigest()


class QwenWindowsPrepareTests(unittest.TestCase):
    def test_arm64_preparation_patches_the_fixed_component_input(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source, result = b"const mode = 'stock';\n", b"const mode = 'managed';\n"
            script, node = "qwen-code/lib/cli-entry.js", "node-v22.23.4-win-arm64/node.exe"
            recipe = {"files": [{"path": "cli-entry.js", "sha256": digest(source),
                                 "replacements": [["'stock'", "'managed'"]]}]}
            recipe_bytes = json.dumps(recipe).encode()
            (root / "patch.json").write_bytes(recipe_bytes)
            archive = root / "node.zip"
            with zipfile.ZipFile(archive, "w") as output:
                output.writestr(node, b"fixed Node boundary")
            component = root / "qwen.tgz"
            with tarfile.open(component, "w:gz") as output:
                member = tarfile.TarInfo("package/cli-entry.js")
                member.size = len(source)
                output.addfile(member, io.BytesIO(source))
            target = {"version": "0.26.7", "archive_url": "https://example.invalid/node.zip",
                      "archive_size": archive.stat().st_size,
                      "archive_sha256": digest(archive.read_bytes()),
                      "files": {node: digest(b"fixed Node boundary"), script: digest(source)},
                      "archive_components": [{"archive_url": "https://example.invalid/qwen.tgz",
                          "archive_format": "tar_gz", "archive_size": component.stat().st_size,
                          "archive_sha256": digest(component.read_bytes()),
                          "members": {"package/cli-entry.js": script}}],
                      "candidate": {"patch": {"sha256": digest(recipe_bytes),
                          "reference_outputs": {"cli-entry.js": digest(result)}}}}
            contract = root / "input.json"
            contract.write_text(json.dumps({"aarch64": target}))
            with patch.object(prepare, "CONTRACT", contract), \
                    patch.object(prepare, "__file__", str(root / "prepare_windows.py")):
                receipt = prepare.prepare(archive, root / "output", "aarch64", root)
            self.assertEqual(receipt["architecture"], "aarch64")
            self.assertEqual((root / "output/runtime" / script).read_bytes(), result)
            self.assertEqual((root / "output/runtime" / node).read_bytes(), b"fixed Node boundary")

    def test_fixed_archive_is_patched_without_running_supplier_code(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = b"// fixed source\nconst selected = 'original';\n"
            result = source.replace(b"'original'", b"'managed'")
            script = "qwen-code/lib/cli-entry.js"
            recipe = {"version": "0.26.7", "files": [{
                "path": "cli-entry.js", "sha256": digest(source),
                "replacements": [["'original'", "'managed'"]],
            }]}
            recipe_bytes = json.dumps(recipe).encode()
            (root / "patch.json").write_bytes(recipe_bytes)
            archive = root / "fixed.zip"
            with zipfile.ZipFile(archive, "w") as output:
                output.writestr(script, source)
                output.writestr("unreviewed.cmd", b"must not extract")
            target = {
                "version": "0.26.7", "archive_url": "https://example.invalid/fixed.zip",
                "archive_sha256": digest(archive.read_bytes()),
                "archive_size": archive.stat().st_size, "files": {script: digest(source)},
                "candidate": {"patch": {"sha256": digest(recipe_bytes),
                    "reference_outputs": {"cli-entry.js": digest(result)}}},
            }
            contract = root / "input.json"
            contract.write_text(json.dumps({"key": "qwen", "x86_64": target}))
            output = root / "private output"
            with patch.object(prepare, "CONTRACT", contract), \
                    patch.object(prepare, "__file__", str(root / "prepare_windows.py")):
                receipt = prepare.prepare(archive, output)
            self.assertEqual((output / "runtime" / script).read_bytes(), result)
            self.assertFalse((output / "runtime/unreviewed.cmd").exists())
            self.assertEqual(receipt["supplier_processes_executed"], 0)
            published = json.loads((output / "contract.json").read_text())["x86_64"]
            self.assertEqual(published["original"], {script: digest(source)})
            self.assertEqual(published["files"], {script: digest(result)})
            self.assertEqual(published["patch_sha256"], digest((output / "reviewed.patch").read_bytes()))
            self.assertIn(b"--- a/" + script.encode(), (output / "reviewed.patch").read_bytes())
            # Manufacture again through the actual production patch consumer.
            # This catches zero-context insertion offsets and CRLF conversion.
            installer = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime/install.py"
            node = next(node for node in ast.parse(installer.read_text()).body
                        if isinstance(node, ast.FunctionDef) and node.name == "apply_reviewed_patch")
            namespace = {"re": re}
            exec(compile(ast.Module(body=[node], type_ignores=[]), str(installer), "exec"), namespace)
            (output / "runtime" / script).write_bytes(source)
            namespace["apply_reviewed_patch"](output / "runtime", output / "reviewed.patch",
                                               published["original"])
            self.assertEqual((output / "runtime" / script).read_bytes(), result)

    def test_modified_upstream_is_rejected_before_creating_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "wrong.zip"
            archive.write_bytes(b"not the reviewed archive")
            with self.assertRaisesRegex(ValueError, "differs from the fixed upstream"):
                prepare.prepare(archive, root / "must not exist")
            self.assertFalse((root / "must not exist").exists())
