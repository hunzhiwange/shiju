"""Exercise the production component installer with fixed local download fixtures."""

import ast
import copy
import gzip
import hashlib
import io
import json
import os
import re
from pathlib import Path
import shutil
import sys
import tarfile
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import urllib.request

SOURCE = Path(__file__).resolve().parents[2] / "crates/libs/acp-agent-registry/src/managed_runtime"
sys.path.insert(0, str(SOURCE))
import windows_components


def sha(data):
    return hashlib.sha256(data).hexdigest()


def package(entries):
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w", format=tarfile.USTAR_FORMAT) as stream:
        for name, data in entries:
            member = tarfile.TarInfo("package/" + name)
            member.size = len(data)
            stream.addfile(member, io.BytesIO(data))
    raw = output.getvalue()
    return gzip.compress(raw), len(raw)


def recipe(extra=()):
    node = b"fixed node fixture"
    payloads = {"https://nodejs.org/fixture/node.exe": node}
    members = {"bundle/gemini.js": b"// fixed entry\n", "LICENSE": b"fixture license\n"}
    npm, unpacked = package([*members.items(), *extra])
    payloads["https://registry.npmjs.org/fixture.tgz"] = npm
    components = [
        {"format": "raw", "url": "https://nodejs.org/fixture/node.exe", "size": len(node),
         "sha256": sha(node), "files": {"node.exe": {"size": len(node), "sha256": sha(node)}}},
        {"format": "npm_tgz", "url": "https://registry.npmjs.org/fixture.tgz", "size": len(npm),
         "sha256": sha(npm), "unpacked_size": unpacked, "prefix": "node_modules/@google/gemini-cli",
         "files": {name: {"size": len(data), "sha256": sha(data)} for name, data in members.items()}},
    ]
    files = {"node.exe": sha(node)}
    files.update({"node_modules/@google/gemini-cli/" + name: sha(data) for name, data in members.items()})
    return {"status": "reviewed", "layout": "standalone", "archive_format": "components",
            "components": components, "files": files, "cli_local": False, "session_model": False}, payloads


class Response(io.BytesIO):
    def __init__(self, data):
        super().__init__(data)
        self.headers = {"Content-Length": str(len(data))}


def installer_namespace(assets, runtime, contract):
    (assets / "contract.json").write_text(json.dumps({"key": "gemini", "x86_64": contract}), encoding="utf-8")
    source = SOURCE / "install.py"
    tree = ast.parse(source.read_text(encoding="utf-8"))
    functions = ast.Module(body=[node for node in tree.body if isinstance(node, ast.FunctionDef)
                                and node.name in ("copy_download", "digest", "apply_reviewed_patch", "install_windows_native")],
                           type_ignores=[])
    namespace = {"assets": assets, "runtime": runtime, "agent": "gemini", "hashlib": hashlib,
                 "json": json, "os": SimpleNamespace(name="nt"), "sys": sys, "time": time, "re": re}
    exec(compile(functions, str(source), "exec"), namespace)
    return namespace


class WindowsAcpComponentsTests(unittest.TestCase):
    def install(self, contract, payloads, patch_bytes=None, *, open_response=None):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        assets, runtime = root / "assets", root / "runtime"
        assets.mkdir()
        if patch_bytes is not None:
            (assets / "reviewed.patch").write_bytes(patch_bytes)
        namespace = installer_namespace(assets, runtime, contract)
        opener = Mock()
        opener.open.side_effect = open_response or (lambda url, **_: Response(payloads[url]))
        with patch("urllib.request.build_opener", return_value=opener):
            namespace["install_windows_native"]("x86_64")
        return runtime, assets, opener

    def test_exact_component_patch_pins_inputs_outputs_and_patch_identity(self):
        contract, payloads = recipe()
        name = "node_modules/@google/gemini-cli/bundle/gemini.js"
        patch_bytes = (f"--- a/{name}\n+++ b/{name}\n@@ -1 +1 @@\n"
                       "-// fixed entry\n+// managed entry with history\n").encode()
        contract["original"] = {name: contract["files"][name]}
        contract["files"][name] = sha(b"// managed entry with history\n")
        contract["patch_sha256"] = sha(patch_bytes)
        runtime, _, _ = self.install(contract, payloads, patch_bytes)
        self.assertEqual((runtime / name).read_bytes(), b"// managed entry with history\n")
        for change in ("patch", "output", "input"):
            bad = copy.deepcopy(contract)
            data = patch_bytes
            if change == "patch":
                data += b"tampered\n"
            elif change == "output":
                bad["files"][name] = "0" * 64
            else:
                bad["original"][name] = "0" * 64
            with self.subTest(change=change), self.assertRaises(RuntimeError):
                self.install(bad, payloads, data)

    def test_normal_production_entry_assembles_exact_tree_without_npm_or_shell(self):
        contract, payloads = recipe()
        with patch("subprocess.run", side_effect=AssertionError("no subprocess is permitted")):
            runtime, assets, opener = self.install(contract, payloads)
        actual = {path.relative_to(runtime).as_posix(): windows_components.digest(path)
                  for path in runtime.rglob("*") if path.is_file()}
        self.assertEqual(actual, contract["files"])
        self.assertFalse(list(assets.glob("component-*")))
        self.assertEqual(opener.open.call_count, 2)

    def test_retries_only_the_interrupted_component_and_discards_partial_bytes(self):
        contract, payloads = recipe()
        node_url, npm_url = payloads

        class InterruptedResponse(Response):
            def read1(self, size):
                if self.tell():
                    raise ConnectionResetError(10054, "connection reset while reading")
                return super().read1(min(size, 8))

        open_response = Mock(side_effect=[
            Response(payloads[node_url]),
            ConnectionResetError(10054, "connection reset before response"),
            InterruptedResponse(payloads[npm_url]),
            Response(payloads[npm_url]),
        ])
        with patch.object(time, "sleep") as sleep:
            runtime, assets, _ = self.install(contract, payloads, open_response=open_response)

        self.assertEqual([request.args[0] for request in open_response.call_args_list],
                         [node_url, npm_url, npm_url, npm_url])
        self.assertEqual([delay.args[0] for delay in sleep.call_args_list], [1, 2])
        self.assertEqual((runtime / "node.exe").read_bytes(), payloads[node_url])
        self.assertFalse(list(assets.glob("component-*")))

    def test_stops_after_three_connection_failures_and_identifies_the_component(self):
        contract, payloads = recipe()
        error = urllib.error.URLError(TimeoutError("connection timed out"))
        open_response = Mock(side_effect=error)
        with patch.object(time, "sleep") as sleep, self.assertRaisesRegex(
                RuntimeError, r"component-0 \(nodejs\.org\) after 3 attempts"):
            self.install(contract, payloads, open_response=open_response)
        self.assertEqual(open_response.call_count, 3)
        self.assertEqual(sleep.call_count, 2)

    def test_fixed_length_source_and_member_identity_fail_before_publication(self):
        baseline, sources = recipe()
        for change, category in (("length", "size mismatch"), ("source", "download identity"),
                                 ("member", "member identity"), ("member_size", "member identity")):
            contract, payloads = copy.deepcopy(baseline), dict(sources)
            if change == "length":
                contract["components"][0]["size"] += 1
            elif change == "source":
                url = contract["components"][0]["url"]
                payloads[url] = b"X" * len(payloads[url])
            elif change == "member":
                member = contract["components"][1]["files"]["bundle/gemini.js"]
                member["sha256"] = "0" * 64
                contract["files"]["node_modules/@google/gemini-cli/bundle/gemini.js"] = member["sha256"]
            else:
                contract["components"][1]["files"]["bundle/gemini.js"]["size"] += 1
            with self.subTest(change=change), self.assertRaisesRegex(RuntimeError, category):
                self.install(contract, payloads)

    def test_no_unlisted_member_duplicate_or_oversized_tar_is_extracted(self):
        for extra in (("extra.js", b"unreviewed"), ("bundle/gemini.js", b"duplicate")):
            contract, payloads = recipe([extra])
            with self.subTest(extra=extra[0]), self.assertRaises(RuntimeError):
                self.install(contract, payloads)
        contract, payloads = recipe()
        contract["components"][1]["unpacked_size"] = 1024
        with self.assertRaisesRegex(RuntimeError, "unpacked size"):
            self.install(contract, payloads)

    def test_component_union_and_https_are_mandatory(self):
        contract, payloads = recipe()
        contract["files"]["extra.js"] = "0" * 64
        with self.assertRaisesRegex(RuntimeError, "outputs differ"):
            self.install(contract, payloads)
        contract, payloads = recipe()
        contract["components"][0]["url"] = "http://nodejs.org/fixture/node.exe"
        with self.assertRaisesRegex(RuntimeError, "fixed HTTPS"):
            self.install(contract, payloads)
