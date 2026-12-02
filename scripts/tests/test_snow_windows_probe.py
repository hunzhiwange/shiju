"""Snow Windows candidate and gateway gate regressions."""

import base64
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import snow
import verify_acp_windows as verifier


def reject(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def fixture(arch, *, command="", accept_session_model=False):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = arch
    context.query = "?directory=fixture"
    context._report = {}
    context.new_session = Mock(return_value="fixture")
    context.request = Mock(side_effect=[
        json.dumps({"supported": False, "commands": []}),
        reject(snow.NO_ARTIFACT),
        json.dumps({"snow": {"command": command, "args": []}}),
        json.dumps({"snow": False}),
        json.dumps({
            "connected": False,
            "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in snow.SOURCES
            ],
        }),
        reject(snow.NO_MODEL_SOURCE),
        "{}" if accept_session_model else reject(snow.NO_MODEL_SOURCE),
    ])
    return context


@patch.dict("os.environ", {snow.ARCHIVES_ENV: ""})
class SnowWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_record_gate_result_and_fail_deep(self):
        for arch in ("x64", "arm64"):
            with self.subTest(arch=arch):
                context = fixture(arch)
                with self.assertRaisesRegex(
                    verifier.Failure, "^snow_reviewed_windows_npm_runtime_unavailable$",
                ):
                    snow.run(context)
                self.assertTrue(context._report["snow_gateway_gates_observed"])
                self.assertFalse(context._report["snow_candidate"]["archives_checked"])
                self.assertIn(f"@vscode/ripgrep-win32-{arch}",
                              context._report["snow_candidate"]["archive_sha256"])
                context.request.assert_any_call(snow.INSTALL, None, method="POST")
                for source in snow.SOURCES:
                    context.request.assert_any_call(
                        "/session/fixture/acp-model-source" + context.query,
                        {"agent": "snow", "selection": {"source": source}},
                        method="PUT",
                    )

    def test_path_shim_fails_before_source_selection(self):
        context = fixture("x64", command="snow.cmd")
        with self.assertRaisesRegex(verifier.Failure, "^snow_unreviewed_launch_advertised$"):
            snow.run(context)
        context.new_session.assert_not_called()

    def test_unadvertised_source_must_also_reject_selection(self):
        context = fixture("arm64", accept_session_model=True)
        with self.assertRaisesRegex(verifier.Failure, "^snow_session_model_not_rejected$"):
            snow.run(context)
        self.assertNotIn("snow_gateway_gates_observed", context._report)

    def test_archive_requires_digest_and_matching_native_helper(self):
        pe = bytearray(90)
        pe[:2] = b"MZ"
        struct.pack_into("<I", pe, 60, 64)
        pe[64:68] = b"PE\0\0"
        struct.pack_into("<H", pe, 68, snow.PE_MACHINES["arm64"])
        pe[88:90] = b"\x0b\x02"
        package = "@vscode/ripgrep-win32-arm64"
        metadata = {"name": package, "version": "1.18.0", "license": "MIT"}
        files = {"package.json": json.dumps(metadata).encode(), "bin/rg.exe": bytes(pe)}
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp).resolve() / "fixture.tgz"
            with tarfile.open(path, "w:gz") as archive:
                for name, data in files.items():
                    member = tarfile.TarInfo("package/" + name)
                    member.size = len(data)
                    archive.addfile(member, io.BytesIO(data))
            data = path.read_bytes()
            artifact = {
                "version": metadata["version"], "license": metadata["license"],
                "size": len(data), "sha256": hashlib.sha256(data).hexdigest(),
                "integrity": "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode(),
                "members": {
                    name: {"sha256": hashlib.sha256(data).hexdigest()}
                    for name, data in files.items()
                },
            }
            artifact["members"]["bin/rg.exe"]["machine"] = "arm64"
            snow.check_archive(verifier, path, package, artifact)
            artifact["members"]["bin/rg.exe"]["machine"] = "x64"
            with self.assertRaisesRegex(
                verifier.Failure, "^snow_candidate_member_architecture_mismatch$",
            ):
                snow.check_archive(verifier, path, package, artifact)
            path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
            with self.assertRaisesRegex(verifier.Failure, "^snow_candidate_archive_digest_mismatch$"):
                snow.check_archive(verifier, path, package, artifact)
