"""Check the Cortex Code private-gateway negative baseline."""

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
from acp_windows import cortex_code
import verify_acp_windows as verifier


class CortexCodeWindowsProbeTests(unittest.TestCase):
    @staticmethod
    def pe_entry(architecture="x64", offset=64):
        image = bytearray(offset + 24 + 112)
        image[:2] = b"MZ"
        struct.pack_into("<I", image, 60, offset)
        image[offset:offset + 4] = b"PE\0\0"
        struct.pack_into("<H", image, offset + 4, cortex_code.PE_MACHINES[architecture])
        struct.pack_into("<HHH", image, offset + 20, 112, 2, 0x20B)
        return bytes(image)

    def make_context(self, architecture, *, install_status=400, rejected_source=True,
                     installed=False, verified_platform=None):
        def reject(message, status=400):
            return HTTPError("", status, "", {}, io.BytesIO(
                json.dumps({"error": message}).encode("utf-8"),
            ))

        context = verifier.Context.__new__(verifier.Context)
        context.architecture = architecture
        context._report = {}
        context.query = "?directory=fixture"
        context.new_session = Mock(return_value="session-fixture")
        available = [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in ("cli_local", "session_model")
        ]
        context.request = Mock(side_effect=[
            json.dumps({"supported": False, "commands": [],
                        "unavailable_reason": cortex_code.NO_ARTIFACT}),
            reject(cortex_code.NO_ARTIFACT, install_status),
            json.dumps({cortex_code.AGENT: {"command": "", "args": []}}),
            json.dumps({cortex_code.AGENT: installed}),
            json.dumps({"connected": False, "model_source_capabilities": available,
                        "verified_platform": verified_platform}),
            reject(cortex_code.NO_MODEL_SOURCE),
            reject(cortex_code.NO_MODEL_SOURCE) if rejected_source else "{}",
        ])
        return context

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_both_architectures_fail_deep_after_production_rejections(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = self.make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^cortex_code_managed_vendor_tar_install_unavailable$",
                ):
                    cortex_code.run(context)
                self.assertEqual(context.request.call_count, 7)
                route = "/session/session-fixture/acp-model-source" + context.query
                context.request.assert_any_call(
                    route,
                    {"agent": "cortex-code", "selection": {"source": "cli_local"}},
                    method="PUT",
                )
                context.request.assert_called_with(
                    route,
                    {"agent": "cortex-code", "selection": {
                        "source": "session_model", "model": "cortex-fixture/cortex-windows",
                    }},
                    method="PUT",
                )

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_other_install_error_stops_before_source_checks(self):
        context = self.make_context("arm64", install_status=403)
        with self.assertRaisesRegex(verifier.Failure, "^cortex_code_install_not_rejected$"):
            cortex_code.run(context)
        self.assertEqual(context.request.call_count, 2)

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_selected_source_is_checked_even_when_advertisement_is_closed(self):
        context = self.make_context("x64", rejected_source=False)
        with self.assertRaisesRegex(verifier.Failure, "^cortex_code_session_model_not_rejected$"):
            cortex_code.run(context)

    def test_candidate_archive_requires_pinned_size_and_digest(self):
        data = b"archive fixture"
        metadata = {"size": len(data), "archive_sha256": hashlib.sha256(data).hexdigest(),
                    "archive_root": "coco"}
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "cortex.tar.gz"
            archive.write_bytes(data[:-1])
            with self.assertRaisesRegex(verifier.Failure, "^cortex_code_candidate_size_mismatch$"):
                cortex_code.check_archive(verifier, archive, metadata, "x64")
            archive.write_bytes(data[:-1] + b"?")
            with self.assertRaisesRegex(verifier.Failure, "^cortex_code_candidate_digest_mismatch$"):
                cortex_code.check_archive(verifier, archive, metadata, "x64")

    @patch.dict("os.environ", {"SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE": ""})
    def test_unreviewed_runtime_or_verified_platform_is_rejected(self):
        for fields, reason in (
            ({"installed": True}, "unreviewed_runtime_discovered"),
            ({"verified_platform": "Darwin arm64"}, "unverified_release_advertised"),
        ):
            with self.subTest(reason=reason), self.assertRaisesRegex(
                verifier.Failure, "^cortex_code_" + reason + "$",
            ):
                cortex_code.run(self.make_context("x64", **fields))

    def test_candidate_archive_requires_original_version_and_regular_entry(self):
        entry = self.pe_entry()
        version = cortex_code.VERSION.encode("ascii") + b"\n"
        cases = (
            (version, entry, False, None),
            (b"wrong version", entry, False, "version_mismatch"),
            (version, entry + b"tampered", False, "entry_digest_mismatch"),
            (version, b"not a PE", False, "invalid_pe"),
            (version, self.pe_entry("arm64"), False, "wrong_architecture"),
            (version, None, False, "member_missing"),
            (version, None, True, "member_invalid"),
        )
        for release, image, link, failure in cases:
            with self.subTest(failure=failure), tempfile.TemporaryDirectory() as directory:
                archive = Path(directory).resolve() / "cortex.tar.gz"
                with tarfile.open(archive, "w:gz") as bundle:
                    for name, data in (("cortex-version.txt", release), ("cortex.exe", image)):
                        member = tarfile.TarInfo("coco/" + name)
                        if data is not None:
                            member.size = len(data)
                            bundle.addfile(member, io.BytesIO(data))
                        elif link:
                            member.type = tarfile.SYMTYPE
                            member.linkname = "other.exe"
                            bundle.addfile(member)
                metadata = {
                    "size": archive.stat().st_size,
                    "archive_root": "coco",
                    "archive_sha256": verifier.sha256(archive),
                    "entry_sha256": hashlib.sha256(entry).hexdigest(),
                }
                if failure is None:
                    cortex_code.check_archive(verifier, archive, metadata, "x64")
                else:
                    with self.assertRaisesRegex(
                        verifier.Failure, "^cortex_code_candidate_" + failure + "$",
                    ):
                        cortex_code.check_archive(verifier, archive, metadata, "x64")

    def test_entry_accepts_each_native_machine_and_streams_distant_header(self):
        for architecture in cortex_code.PE_MACHINES:
            for offset in (64, 1024 * 1024 + 71):
                with self.subTest(architecture=architecture, offset=offset):
                    image = self.pe_entry(architecture, offset)
                    cortex_code.check_entry(verifier.check, io.BytesIO(image), len(image),
                                            architecture, hashlib.sha256(image).hexdigest())

    def test_entry_rejects_wrong_machine_even_with_matching_digest(self):
        for architecture, other in (("x64", "arm64"), ("arm64", "x64")):
            image = self.pe_entry(other)
            with self.subTest(architecture=architecture), self.assertRaisesRegex(
                verifier.Failure, "^cortex_code_candidate_wrong_architecture$",
            ):
                cortex_code.check_entry(verifier.check, io.BytesIO(image), len(image),
                                        architecture, hashlib.sha256(image).hexdigest())

    def test_entry_rejects_malformed_headers_even_with_matching_digest(self):
        original = self.pe_entry()
        cases = [b"not a PE", original[:63], original[:-1]]
        for position, data in (
            (60, struct.pack("<I", 63)),
            (60, struct.pack("<I", len(original))),
            (64, b"fake"),
            (84, struct.pack("<H", 111)),
            (86, struct.pack("<H", 0x2002)),
            (86, struct.pack("<H", 0)),
            (88, struct.pack("<H", 0x10B)),
        ):
            image = bytearray(original)
            image[position:position + len(data)] = data
            cases.append(bytes(image))
        for index, image in enumerate(cases):
            with self.subTest(case=index), self.assertRaisesRegex(
                verifier.Failure, "^cortex_code_candidate_invalid_pe$",
            ):
                cortex_code.check_entry(verifier.check, io.BytesIO(image), len(image),
                                        "x64", hashlib.sha256(image).hexdigest())
