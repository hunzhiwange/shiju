"""Unit coverage for Junie's Windows install and model-source probes."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import junie
import verify_acp_windows as verifier


def model_gate_responses():
    def rejected():
        body = io.BytesIO(json.dumps({"error": junie.NO_MODEL_SOURCE}).encode())
        return HTTPError("", 400, "", {}, body)

    return [
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in junie.MODEL_SOURCES
        ]}),
        rejected(),
        rejected(),
    ]


class JunieProbeTests(unittest.TestCase):
    def setUp(self):
        self.context = verifier.Context.__new__(verifier.Context)
        self.context.query = "?directory=workspace"
        self.context.new_session = Mock(return_value="junie-fixture")

    def check_dependency_tamper(self, response, failure=None):
        for label, name in (("jar", "junie.jar"), ("launcher_config", "junie.cfg"),
                            ("jvm", "jvm.dll")):
            with self.subTest(label=label), tempfile.TemporaryDirectory() as temp:
                path = Path(temp) / name
                original = b"pinned Junie dependency"
                path.write_bytes(original)
                digest = verifier.sha256(path)
                self.context.request = Mock(side_effect=[
                    json.dumps({"junie": False}), json.dumps({"junie": True}),
                ])

                def install(_context, _verifier):
                    self.assertNotEqual(path.read_bytes(), original)
                    if isinstance(response, Exception):
                        raise response
                    return response

                with patch.object(junie, "install", side_effect=install) as installer:
                    if failure:
                        error_type = type(response) if isinstance(response, Exception) else verifier.Failure
                        with self.assertRaisesRegex(error_type, failure.format(label=label)):
                            junie.check_tamper(self.context, verifier, path, digest, label)
                    else:
                        junie.check_tamper(self.context, verifier, path, digest, label)
                        self.assertEqual(self.context.request.call_count, 2)
                    installer.assert_called_once_with(self.context, verifier)
                self.assertEqual(path.read_bytes(), original)

    def test_dependency_tamper_is_rejected_and_restored(self):
        self.check_dependency_tamper({
            "success": False, "message": "Windows ACP artifact checksum mismatch",
        })

    def test_dependency_tamper_install_success_is_not_accepted(self):
        self.check_dependency_tamper({"success": True},
                                     "^junie_tampered_{label}_install_not_rejected$")

    def test_dependency_tamper_unrelated_install_failure_is_not_accepted(self):
        self.check_dependency_tamper({"success": False, "message": "download failed"},
                                     "^junie_tampered_{label}_install_not_rejected$")

    def test_dependency_is_restored_when_gateway_request_fails(self):
        self.check_dependency_tamper(OSError("gateway disconnected"), "^gateway disconnected$")

    def test_installed_stock_bundle_still_does_not_satisfy_deep_acceptance(self):
        self.context.architecture = "arm64"
        self.context.request = Mock(side_effect=model_gate_responses())
        with patch.object(junie, "check_install", return_value=Path("junie.exe")) as install, \
             patch.object(junie, "check_stock_entry") as stock:
            with self.assertRaisesRegex(verifier.Failure, "^junie_windows_reviewed_isolation_bridge_missing$"):
                junie.run(self.context)
        self.assertEqual(install.call_args.args[2]["status"], "reviewed")
        stock.assert_called_once_with(self.context, verifier, Path("junie.exe"), ["--acp=true"])
        route = "/session/junie-fixture/acp-model-source?directory=workspace"
        self.assertEqual(self.context.request.call_args_list[-2:], [
            call(route, {"agent": "junie", "selection": {"source": source}}, method="PUT")
            for source in junie.MODEL_SOURCES
        ])

    def test_accepted_session_model_is_reported(self):
        responses = model_gate_responses()
        responses[-1] = "{}"
        self.context.request = Mock(side_effect=responses)
        with self.assertRaisesRegex(verifier.Failure, "^junie_session_model_not_rejected$"):
            junie.check_model_gates(self.context, verifier.check)

    def test_jar_is_restored_even_if_gateway_wrongly_accepts_tampering(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self.context.root, self.context._report = root, {}
            self.context.env = {"LOCALAPPDATA": str(root)}
            self.context.architecture = "x64"
            runtime = root / "shiju/acp-runtime/windows/junie-4100.5-x86_64"
            original = {
                "junie/junie.exe": b"launcher",
                "junie/runtime/bin/java.exe": b"java",
                "junie/app/junie-release-4100.5-windows-amd64.jar": b"jar",
            }
            contract = {
                "version": "4100.5", "args": ["--acp=true"],
                "bin": "junie/junie.exe", "engine": "junie/runtime/bin/java.exe",
                "archive_sha256": "a" * 64,
                "files": {key: hashlib.sha256(value).hexdigest() for key, value in original.items()},
            }
            entry = runtime / contract["bin"]
            jar_name = next(name for name in original if name.endswith(".jar"))
            self.context.request = Mock(side_effect=[
                json.dumps({"supported": True, "commands": []}),
                json.dumps({"junie": {"command": ""}}),
                json.dumps({"junie": False}),
                json.dumps({"junie": True}),
                json.dumps({"junie": {"command": str(entry), "args": contract["args"]}}),
                json.dumps({"junie": True}),
            ])

            def install(_context, _verifier):
                if entry.is_file():
                    return {"success": True, "steps": []}
                for name, contents in original.items():
                    path = runtime / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(contents)
                return {"success": True, "steps": ["发布托管运行时"]}

            with patch.object(junie, "install", side_effect=install):
                reader = SimpleNamespace(check=verifier.check, linked=verifier.linked,
                                         sha256=verifier.sha256, pe_architecture=lambda _: "x64")
                with self.assertRaisesRegex(verifier.Failure, "^junie_tampered_jar_discovered$"):
                    junie.check_install(self.context, reader, contract)
            self.assertEqual((runtime / jar_name).read_bytes(), original[jar_name])
