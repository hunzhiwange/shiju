"""Pi runtime graph, exact archive projection and production component wiring."""
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import struct
import tarfile
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
sys.path.insert(0, str(RUNTIME))
import windows_components
import windows_pi_components as reader

spec = importlib.util.spec_from_file_location("pi_freeze_windows", ROOT / "patches/acp-model-source/pi/freeze_windows.py")
freeze = importlib.util.module_from_spec(spec)
spec.loader.exec_module(freeze)


def archive(entries):
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w:gz", format=tarfile.PAX_FORMAT) as bundle:
        for name, data, kind in entries:
            info = tarfile.TarInfo(name)
            info.type = kind
            info.size = len(data) if kind == tarfile.REGTYPE else 0
            bundle.addfile(info, io.BytesIO(data) if info.size else None)
    return output.getvalue()


class PiWindowsRuntimeTests(unittest.TestCase):
    def test_resolves_original_workspace_and_nested_versions(self):
        packages = {
            "packages/coding-agent": {"dependencies": {"@mariozechner/pi-ai": "^0.73.1", "zod": "^3"}},
            "node_modules/@mariozechner/pi-ai": {"link": True, "resolved": "packages/ai"},
            "packages/ai": {"dependencies": {"zod": "^4"}},
            "packages/coding-agent/node_modules/zod": {"version": "3.25.76"},
            "node_modules/zod": {"version": "4.4.3"},
            "node_modules/unrelated-dev-tool": {"version": "1.0.0"},
        }
        selected, omitted = freeze.closure(packages, "packages/coding-agent", "x64")
        self.assertEqual(selected["packages/coding-agent/node_modules/zod"]["version"], "3.25.76")
        self.assertEqual(selected["node_modules/zod"]["version"], "4.4.3")
        self.assertIn("packages/ai", selected)
        self.assertNotIn("node_modules/unrelated-dev-tool", selected)
        self.assertEqual(omitted, [])

    def test_selects_native_optional_architecture_and_rejects_missing_required_lock(self):
        packages = {
            "": {"optionalDependencies": {"native-x64": "1", "native-arm64": "1", "koffi": "1"}},
            "node_modules/native-x64": {"os": ["win32"], "cpu": ["x64"]},
            "node_modules/native-arm64": {"os": ["win32"], "cpu": ["arm64"]},
        }
        for arch in ("x64", "arm64"):
            selected, omitted = freeze.closure(packages, "", arch)
            self.assertIn("node_modules/native-" + arch, selected)
            self.assertEqual(len(omitted), 2)
        with self.assertRaisesRegex(ValueError, "absent from original lock"):
            freeze.closure({"": {"dependencies": {"missing": "*"}}}, "", "x64")

    def test_extracts_reviewed_redundant_member_without_materializing_alias(self):
        payload = b"export const fixed = 1;\n"
        data = archive([(name, payload, tarfile.REGTYPE) for name in
                        ("package/./dist/index.js", "package/dist/index.js")])
        component = freeze.npm_component(data, "https://registry.npmjs.org/fixture.tgz", "node_modules/fixture")
        self.assertEqual(set(component["files"]), {"dist/index.js"})
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "input.tgz"
            source.write_bytes(data)
            runtime = root / "runtime"
            runtime.mkdir()
            reader.extract(source, runtime, component["files"], "package", len(gzip.decompress(data)))
            self.assertEqual((runtime / "dist/index.js").read_bytes(), payload)
            self.assertEqual(len(list(runtime.rglob("*.js"))), 1)

    def test_rejects_changed_duplicate_traversal_link_and_case_alias(self):
        cases = [
            [("package/./dist/index.js", b"changed", tarfile.REGTYPE),
             ("package/dist/index.js", b"fixed", tarfile.REGTYPE)],
            [("package/../escape", b"fixed", tarfile.REGTYPE)],
            [("package/link", b"", tarfile.SYMTYPE)],
            [("package/Index.js", b"fixed", tarfile.REGTYPE),
             ("package/index.js", b"fixed", tarfile.REGTYPE)],
        ]
        for entries in cases:
            with self.subTest(entries=entries), self.assertRaises((ValueError, RuntimeError)):
                freeze.npm_component(archive(entries), "https://registry.npmjs.org/fixture.tgz", "node_modules/fixture")

    def test_long_pax_paths_are_checked_and_sparse_metadata_is_rejected(self):
        info = tarfile.TarInfo("package/dist/" + "a" * 110 + ".js")
        info.size = 5
        info.pax_headers = {"path": info.name, "size": "5", "mtime": "499162500"}
        reader.validate_metadata(info)
        info.pax_headers["GNU.sparse.map"] = "0,5"
        with self.assertRaises(RuntimeError):
            reader.validate_metadata(info)

    def test_native_addon_requires_target_pe_dll(self):
        contents = bytearray(256)
        contents[:2] = b"MZ"
        struct.pack_into("<I", contents, 60, 64)
        contents[64:68] = b"PE\0\0"
        struct.pack_into("<H", contents, 68, 0x8664)
        struct.pack_into("<HHH", contents, 84, 112, 0x2002, 0x20b)
        freeze.native_member(contents, "x64", True)
        with self.assertRaises(ValueError):
            freeze.native_member(contents, "arm64", True)
        with self.assertRaises(ValueError):
            freeze.native_member(contents, "x64", False)

    def test_shared_installer_assembles_pi_and_applies_pinned_patch(self):
        original, managed = b"official", b"managed"
        data = archive([(name, original, tarfile.REGTYPE) for name in
                        ("package/./dist/index.js", "package/dist/index.js")])
        component = freeze.npm_component(data, "https://registry.npmjs.org/fixture.tgz", "node_modules/pi-acp")
        node = b"fixed-node-fixture"
        entry = "node_modules/pi-acp/dist/index.js"
        patch = b"reviewed-patch-fixture"
        contract = {
            "package": "pi-acp", "archive_format": "components", "components": [
                {"format": "raw", "url": "https://nodejs.org/fixture.exe", "size": len(node),
                 "sha256": freeze.sha(node), "files": {"node.exe": {"size": len(node), "sha256": freeze.sha(node)}}},
                component,
            ], "files": {"node.exe": freeze.sha(node), entry: freeze.sha(managed)},
            "original": {entry: freeze.sha(original)}, "patch_sha256": freeze.sha(patch),
        }

        class Opener:
            def open(self, url, timeout):
                return io.BytesIO(node if url.endswith(".exe") else data)

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            assets = root / "assets"
            assets.mkdir()
            (assets / "reviewed.patch").write_bytes(patch)

            def copy(source, destination, size):
                payload = source.read()
                self.assertEqual(len(payload), size)
                destination.write(payload)

            def apply(runtime, patch_path, originals):
                self.assertEqual(patch_path.read_bytes(), patch)
                self.assertEqual(originals, contract["original"])
                self.assertEqual((runtime / entry).read_bytes(), original)
                (runtime / entry).write_bytes(managed)

            runtime = root / "runtime"
            windows_components.install(contract, assets, runtime, Opener(), copy, apply)
            self.assertEqual((runtime / entry).read_bytes(), managed)
            self.assertEqual((runtime / "node.exe").read_bytes(), node)

    def test_adapter_patch_uses_fixed_node_script_and_state_override(self):
        source = ('    const cmd = params.piCommand ?? "pi";\n'
                  '    const args = ["--mode", "rpc", "--no-themes"];\n'
                  'function getPiAcpDir() {\n  return join(homedir(), ".pi", "pi-acp");\n}\n').encode()
        output, patch = freeze.patch_adapter(source)
        self.assertIn(b"const cmd = process.execPath", output)
        self.assertIn(freeze.ENGINE.encode(), output)
        self.assertIn(b"const args = [engine,", output)
        self.assertIn(b"process.env.PI_ACP_STATE_DIR", output)
        self.assertIn(b"Windows Pi engine overrides are forbidden", output)
        self.assertIn(("--- a/" + freeze.ENTRY).encode(), patch)
        with self.assertRaises(ValueError):
            freeze.patch_adapter(b"different release")

    def test_both_production_recipes_preserve_original_dependency_provenance(self):
        contract = json.loads(freeze.CONTRACT.read_text())
        sources = json.loads((freeze.ASSETS / "windows-sources.json").read_text())
        self.assertEqual(sources["original_locks"]["adapter"]["sha256"], freeze.LOCKS["adapter"][1])
        for arch, target in (("x64", "x86_64"), ("arm64", "aarch64")):
            recipe = contract[target]
            self.assertEqual(recipe["status"], "reviewed")
            self.assertEqual(recipe["script"], freeze.ENTRY)
            self.assertEqual(recipe["args"], [])
            self.assertFalse(recipe["cli_local"] or recipe["session_model"])
            inputs = {}
            for component in recipe["components"]:
                for name, pin in component["files"].items():
                    path = component.get("prefix", "")
                    path = path + "/" + name if path else name
                    self.assertNotIn(path, inputs)
                    inputs[path] = pin["sha256"]
            self.assertEqual(inputs, recipe["files"] | recipe["original"])
            self.assertEqual(recipe["patch_sha256"], freeze.sha(freeze.PATCH.read_bytes()))
            selected = sources["targets"][arch]["packages"]
            self.assertEqual(len(selected) + 2, len(recipe["components"]))
            self.assertIn("@mariozechner/clipboard-win32-" + arch + "-msvc", {p["package"] for p in selected})
            for package in selected:
                self.assertTrue(package["integrity"].startswith("sha512-"))


if __name__ == "__main__":
    unittest.main()
