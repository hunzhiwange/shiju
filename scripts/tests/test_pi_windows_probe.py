"""Exercise Pi Windows candidate identity and the gateway rejection probe."""

import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import pi
import verify_acp_windows as verifier

RUNTIME = Path(tempfile.gettempdir()) / "shiju-pi-probe-fixture"


def rejection(reason, status=400):
    return HTTPError("", status, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    selection_error = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
    return [
        json.dumps({"supported": True, "commands": []}),
        json.dumps({pi.AGENT: {"command": str(RUNTIME / "node.exe"),
                              "args": [str(RUNTIME / "node_modules/pi-acp/dist/index.js")]}}),
        json.dumps({pi.AGENT: True}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in pi.SOURCES
        ]}),
        rejection(selection_error),
        rejection(selection_error),
    ]


class PiWindowsProbeTests(unittest.TestCase):
    def gateway(self, replies):
        context = Mock(query="?directory=workspace")
        context.new_session.return_value = "fixture"
        context.request.side_effect = replies
        return context

    def test_checks_both_architectures_against_reviewed_source_pins(self):
        with patch.dict("os.environ", {pi.INPUTS_ENV: ""}):
            for architecture in pi.TARGETS:
                with self.subTest(architecture=architecture):
                    context = Mock(architecture=architecture, _report={})
                    pi.inspect_candidate(context, verifier)
                    candidate = context._report["pi_candidate"]
                    self.assertEqual(candidate["architecture"], architecture)
                    self.assertEqual(candidate["adapter_version"], "0.0.22")
                    self.assertEqual(candidate["engine_version"], "0.73.1")
                    self.assertFalse(candidate["local_inputs_verified"])

    def test_rejects_same_size_tampering(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "node.exe"
            path.write_bytes(b"original")
            pin = {"size": path.stat().st_size, "sha256": verifier.sha256(path)}
            pi.verify_file(verifier, path, pin, "node")
            path.write_bytes(b"tampered")
            with self.assertRaisesRegex(verifier.Failure, "^pi_node_digest_mismatch$"):
                pi.verify_file(verifier, path, pin, "node")

    def test_verifies_archive_metadata_and_entry_separately(self):
        entry = b"fixture entry"
        pin = {"package": "pi-acp", "version": "0.0.22", "license": "MIT",
               "entry": "dist/index.js", "upstream_entry_sha256": hashlib.sha256(entry).hexdigest()}
        metadata = {key: pin[key] for key in ("version", "license")}
        metadata["name"] = pin["package"]
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "fixture.tgz"
            with tarfile.open(archive, "w:gz") as bundle:
                for name, data in (("package/package.json", json.dumps(metadata).encode()),
                                   ("package/dist/index.js", entry)):
                    member = tarfile.TarInfo(name)
                    member.size = len(data)
                    bundle.addfile(member, io.BytesIO(data))
            pin.update(size=archive.stat().st_size, archive_sha256=verifier.sha256(archive))
            pi.verify_package(verifier, archive, pin, "adapter", "upstream_entry_sha256")
            with self.assertRaisesRegex(verifier.Failure, "^pi_adapter_identity_mismatch$"):
                pi.verify_package(verifier, archive, dict(pin, version="other"),
                                  "adapter", "upstream_entry_sha256")
            with self.assertRaisesRegex(verifier.Failure, "^pi_adapter_entry_digest_mismatch$"):
                pi.verify_package(verifier, archive, dict(pin, upstream_entry_sha256="0" * 64),
                                  "adapter", "upstream_entry_sha256")

    def test_rejects_unreviewed_version_and_platform_advertisements(self):
        for field, value in (("verified_cli_release", "0.0.22"),
                             ("verified_platform", "Darwin arm64")):
            with self.subTest(field=field):
                replies = gateway_replies()
                options = json.loads(replies[3])
                options[field] = value
                replies[3] = json.dumps(options)
                with self.assertRaisesRegex(verifier.Failure, "^pi_unreviewed_identity_advertised$"):
                    pi.verify_gateway_gates(self.gateway(replies), verifier.check)

    def test_checks_install_and_both_model_source_rejections(self):
        context = self.gateway(gateway_replies())
        pi.verify_gateway_gates(context, verifier.check)
        self.assertEqual(context.request.call_count, 6)
        for call, source in zip(context.request.call_args_list[-2:], pi.SOURCES):
            self.assertEqual(call.args[0], "/session/fixture/acp-model-source?directory=workspace")
            self.assertEqual(call.args[1]["selection"]["source"], source)
            self.assertEqual(call.kwargs, {"method": "PUT"})

    def test_rejects_unreviewed_launch_and_wrong_error(self):
        replies = gateway_replies()
        replies[1] = json.dumps({pi.AGENT: {"command": "npx", "args": ["pi-acp"]}})
        with self.assertRaisesRegex(verifier.Failure, "^pi_installed_launch_identity_mismatch$"):
            pi.verify_gateway_gates(self.gateway(replies), verifier.check)
        replies = gateway_replies()
        replies[-1] = rejection(pi.NO_MODEL_SOURCE, 401)
        with self.assertRaisesRegex(verifier.Failure, "^pi_session_model_not_rejected$"):
            pi.verify_gateway_gates(self.gateway(replies), verifier.check)
        replies = gateway_replies()
        replies[-1] = rejection("This CLI has no verified entry point for the selected model source")
        with self.assertRaisesRegex(verifier.Failure, "^pi_session_model_not_rejected$"):
            pi.verify_gateway_gates(self.gateway(replies), verifier.check)
