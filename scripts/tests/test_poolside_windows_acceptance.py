"""Unit coverage for the Poolside Windows diagnostic and gateway gates."""

from contextlib import contextmanager
from io import BytesIO
import gzip
import hashlib
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import poolside
import verify_acp_windows as verifier


class PoolsideWindowsTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = {}
        self.context = verifier.Context(
            agent="poolside", model="loopback", architecture="x64", root=root, workspace=root,
            env={"SystemRoot": str(root / "Windows")}, credential_ref=None, report=self.report,
        )

    def test_stock_launch_requires_an_explicit_archive(self):
        with patch.dict(poolside.os.environ, {"SHIJU_ACP_WINDOWS_POOLSIDE_STOCK": "1"}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "poolside_stock_input_invalid"):
                poolside.run(self.context)

    def test_stock_diagnostic_checks_version_and_only_requests_initialize(self):
        entry = self.context.root / "pool-windows-amd64.exe"
        child = Mock()
        child.wait.return_value = 0

        @contextmanager
        def native_process(command, cwd, env, log, receipt):
            self.assertEqual(command, [str(entry), "--version"])
            self.assertEqual(cwd, self.context.workspace)
            self.assertTrue(Path(env["XDG_CONFIG_HOME"]).is_relative_to(self.context.root))
            log.write_text(poolside.VERSION, encoding="utf-8")
            yield child, object()
            receipt["remaining_processes"] = 0

        with (
            patch.object(verifier, "native_process", native_process),
            patch.object(verifier, "native_architecture", return_value="x64"),
            patch.object(self.context, "request", return_value='"authentication_required"') as request,
        ):
            poolside.check_stock_entry(self.context, verifier, entry)

        request.assert_called_once_with(poolside.STOCK_DIAGNOSTIC, {
            "command": str(entry), "args": ["acp", "--sandbox", "required"],
            "env": {
                "XDG_CONFIG_HOME": str(self.context.root / "poolside-stock-config"),
                "PATH": str(Path(self.context.env["SystemRoot"]) / "System32"),
            },
        })
        self.assertEqual(self.report["poolside_stock"]["initialize"], "authentication_required")
        self.assertEqual(self.report["poolside_stock"]["version"], poolside.VERSION)

    def test_closed_sources_must_not_publish_historical_verification_metadata(self):
        def request(route, body=None, method=None):
            if route.startswith(poolside.INSTALL):
                if method == "POST":
                    payload = json.dumps({"error": poolside.CONSENT_REQUIRED}).encode()
                    raise HTTPError(route, 400, "unavailable", {}, BytesIO(payload))
                contract = json.loads((verifier.ROOT / (
                    "crates/libs/acp-agent-registry/src/managed_runtime/windows/poolside.json"
                )).read_text())
                return json.dumps({"supported": True, "commands": [], "terms": {
                    "agent": "poolside", "version": poolside.VERSION, "architecture": "x86_64",
                    "archive_sha256": contract["x86_64"]["archive_sha256"],
                    "terms_url": "https://poolside.ai/eula",
                }})
            if route == "/global/config/acp/defaults":
                return '{"poolside": {"command": ""}}'
            if route == "/global/config/acp/installed":
                return '{"poolside": false}'
            self.assertEqual(route, "/acp-model-source/poolside")
            return json.dumps({
                "connected": False, "verified_platform": "Darwin arm64",
                "model_source_capabilities": [
                    {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                    for source in ("cli_local", "session_model")
                ],
            })

        with patch.dict(poolside.os.environ, clear=True), patch.object(self.context, "request", request):
            with self.assertRaisesRegex(verifier.Failure, "poolside_unverified_platform_metadata"):
                poolside.run(self.context)


class PoolsideCandidateTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.context = Mock(root=root, architecture="x64", _report={})
        self.payload = b"fixture PE"
        self.name = "pool-windows-amd64.exe"
        self.entry = root / self.name
        self.archive = root / "candidate.tar.gz"

    def candidate(self, members=None):
        members = members if members is not None else [(self.name, tarfile.REGTYPE)]
        with tarfile.open(self.archive, "w:gz") as archive:
            for name, kind in members:
                member = tarfile.TarInfo(name)
                member.type = kind
                member.size = len(self.payload) if kind == tarfile.REGTYPE else 0
                member.linkname = "outside"
                archive.addfile(member, BytesIO(self.payload) if member.size else None)
        data = self.archive.read_bytes()
        return {"bin": self.name, "archive_size": len(data),
                "archive_sha256": hashlib.sha256(data).hexdigest(),
                "archive_unpacked_size": len(gzip.decompress(data)),
                "bin_size": len(self.payload),
                "files": {self.name: hashlib.sha256(self.payload).hexdigest()}}

    def test_verified_candidate_records_identity_for_each_architecture(self):
        for architecture, suffix in (("x64", "amd64"), ("arm64", "arm64")):
            with self.subTest(architecture=architecture):
                self.context.architecture = architecture
                self.name = f"pool-windows-{suffix}.exe"
                candidate = self.candidate()
                with patch.object(verifier, "pe_architecture", return_value=architecture):
                    entry = poolside.check_candidate(self.context, verifier, self.archive, candidate)
                self.assertEqual(entry.read_bytes(), self.payload)
                self.assertEqual(self.context._report["poolside_candidate"], {
                    "version": poolside.VERSION, "architecture": architecture,
                    "archive_sha256": candidate["archive_sha256"],
                    "entry_sha256": candidate["files"][candidate["bin"]],
                })
                entry.unlink()

    def test_rejects_archive_digest_before_decompression(self):
        candidate = self.candidate()
        candidate["archive_sha256"] = "0" * 64
        with patch.object(poolside.tarfile, "open") as opened:
            with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_archive_mismatch"):
                poolside.check_candidate(self.context, verifier, self.archive, candidate)
        opened.assert_not_called()
        self.assertFalse(self.entry.exists())

    def test_rejects_links_paths_duplicates_and_extra_members_before_writing(self):
        for members in ([], [(self.name, tarfile.SYMTYPE)], [(self.name, tarfile.LNKTYPE)],
                        [("../" + self.name, tarfile.REGTYPE)],
                        [(self.name, tarfile.REGTYPE)] * 2,
                        [(self.name, tarfile.REGTYPE), ("extra", tarfile.REGTYPE)]):
            with self.subTest(members=members):
                candidate = self.candidate(members)
                with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_archive_layout"):
                    poolside.check_candidate(self.context, verifier, self.archive, candidate)
                self.assertFalse(self.entry.exists())

    def test_rejects_excessive_unpacked_size_before_writing(self):
        candidate = self.candidate()
        with patch.object(poolside, "MAX_ENTRY_SIZE", candidate["archive_unpacked_size"] - 1):
            with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_unpacked_size_invalid"):
                poolside.check_candidate(self.context, verifier, self.archive, candidate)
        self.assertFalse(self.entry.exists())

    def test_rejected_executable_is_removed_and_not_reported(self):
        for reason in ("digest", "architecture"):
            with self.subTest(reason=reason):
                candidate = self.candidate()
                if reason == "digest":
                    candidate["files"][candidate["bin"]] = "0" * 64
                with patch.object(verifier, "pe_architecture", return_value="arm64"):
                    with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_.*mismatch"):
                        poolside.check_candidate(self.context, verifier, self.archive, candidate)
                self.assertFalse(self.entry.exists())
                self.assertNotIn("poolside_candidate", self.context._report)

    def test_existing_destination_is_never_overwritten_or_removed(self):
        candidate = self.candidate()
        self.entry.write_bytes(b"existing")
        with self.assertRaises(FileExistsError):
            poolside.check_candidate(self.context, verifier, self.archive, candidate)
        self.assertEqual(self.entry.read_bytes(), b"existing")

    def test_malformed_archive_has_a_stable_failure_category(self):
        self.archive.write_bytes(b"invalid gzip")
        candidate = {"bin": self.name, "archive_size": self.archive.stat().st_size,
                     "archive_unpacked_size": 10240,
                     "archive_sha256": hashlib.sha256(self.archive.read_bytes()).hexdigest()}
        with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_archive_invalid"):
            poolside.check_candidate(self.context, verifier, self.archive, candidate)
        self.assertFalse(self.entry.exists())


    def test_sparse_entry_is_rejected_before_destination_creation(self):
        candidate = self.candidate()
        member = tarfile.TarInfo(self.name)
        member.size = len(self.payload)
        member.sparse = [(0, len(self.payload))]
        with patch.object(poolside.tarfile, "open") as opened:
            archive = opened.return_value.__enter__.return_value
            archive.next.return_value = member
            with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_archive_layout"):
                poolside.check_candidate(self.context, verifier, self.archive, candidate)
            archive.extractfile.assert_not_called()
        self.assertFalse(self.entry.exists())

    def test_short_member_read_removes_partial_destination(self):
        candidate = self.candidate()
        member = tarfile.TarInfo(self.name)
        member.size = len(self.payload)
        with patch.object(poolside.tarfile, "open") as opened:
            archive = opened.return_value.__enter__.return_value
            archive.next.side_effect = [member, None]
            archive.extractfile.return_value = BytesIO(self.payload[:2])
            with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_entry_truncated"):
                poolside.check_candidate(self.context, verifier, self.archive, candidate)
        self.assertFalse(self.entry.exists())
        self.assertNotIn("poolside_candidate", self.context._report)

    def test_exact_unpacked_size_is_required_before_tar_processing(self):
        for delta in (-1, 1):
            with self.subTest(delta=delta):
                candidate = self.candidate()
                candidate["archive_unpacked_size"] += delta
                with patch.object(poolside.tarfile, "open") as opened:
                    with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_unpacked_size_mismatch"):
                        poolside.check_candidate(self.context, verifier, self.archive, candidate)
                opened.assert_not_called()
                self.assertFalse(self.entry.exists())

    def test_exact_entry_size_is_required_before_writing(self):
        candidate = self.candidate()
        candidate["bin_size"] += 1
        with self.assertRaisesRegex(verifier.Failure, "poolside_candidate_archive_layout"):
            poolside.check_candidate(self.context, verifier, self.archive, candidate)
        self.assertFalse(self.entry.exists())

    def test_reviewed_install_manifests_keep_model_sources_closed(self):
        contract = json.loads((verifier.ROOT / (
            "crates/libs/acp-agent-registry/src/managed_runtime/windows/poolside.json"
        )).read_text())
        for architecture, unpacked_size in (
            ("x86_64", 50749440), ("aarch64", 46848000),
        ):
            with self.subTest(architecture=architecture):
                target = contract[architecture]
                candidate = target
                self.assertEqual(target["status"], "reviewed")
                self.assertEqual(candidate["archive_format"], "tar_gz")
                self.assertEqual(candidate["archive_unpacked_size"], unpacked_size)
                self.assertEqual(list(candidate["files"]), [candidate["bin"]])
                self.assertEqual(candidate["args"], ["acp", "--sandbox", "required"])
                self.assertIs(candidate["cli_local"], False)
                self.assertIs(candidate["session_model"], False)
