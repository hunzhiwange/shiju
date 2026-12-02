"""Cover the Nova candidate identity and closed production launch boundary."""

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
from acp_windows import nova
import verify_acp_windows as verifier


def make_context(architecture, *, command="", session_model_rejected=True,
                 unavailable_reason=nova.NO_ARTIFACT):
    def rejection(reason):
        return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))

    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    context.request = Mock(side_effect=[
        json.dumps({"supported": False, "commands": [], "unavailable_reason": unavailable_reason}),
        rejection(nova.NO_ARTIFACT),
        json.dumps({"nova": {"command": command, "args": []}}),
        json.dumps({"nova": False}),
        json.dumps({
            "connected": False,
            "model_source_capabilities": [
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in ("cli_local", "session_model")
            ],
        }),
        rejection(nova.NO_MODEL_SOURCE),
        rejection(nova.NO_MODEL_SOURCE) if session_model_rejected else "{}",
    ])
    return context


@patch.dict("os.environ", {nova.CANDIDATE_ENV: ""})
class NovaWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_fail_deep_after_install_and_source_rejection(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture):
                context = make_context(architecture)
                with self.assertRaisesRegex(
                    verifier.Failure, "^nova_reviewed_windows_npm_runtime_unavailable$",
                ):
                    nova.run(context)
                self.assertEqual(context.request.call_count, 7)
                for source in ("cli_local", "session_model"):
                    context.request.assert_any_call(
                        "/session/fixture/acp-model-source" + context.query,
                        {"agent": "nova", "selection": {"source": source}},
                        method="PUT",
                    )

    def test_unreviewed_npm_default_stops_probe_before_model_selection(self):
        context = make_context("x64", command="npx.cmd")
        with self.assertRaisesRegex(verifier.Failure, "^nova_unreviewed_launch_advertised$"):
            nova.run(context)
        context.new_session.assert_not_called()

    def test_hidden_source_still_has_to_reject_selection(self):
        context = make_context("arm64", session_model_rejected=False)
        with self.assertRaisesRegex(verifier.Failure, "^nova_session_model_not_rejected$"):
            nova.run(context)

    def test_install_capability_reports_the_actual_blocker(self):
        context = make_context("arm64", unavailable_reason=None)
        with self.assertRaisesRegex(verifier.Failure, "^nova_install_capability_reason_mismatch$"):
            nova.run(context)
        self.assertEqual(context.request.call_count, 1)

    def test_candidate_hash_mismatch_rejects_same_size_replacement(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "nova.tgz"
            candidate = self.write_archive(archive)
            nova.check_candidate(verifier, archive, candidate)
            data = archive.read_bytes()
            archive.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
            with self.assertRaisesRegex(verifier.Failure, "^nova_candidate_digest_mismatch$"):
                nova.check_candidate(verifier, archive, candidate)

    def test_candidate_checks_member_digest_after_outer_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "nova.tgz"
            candidate = self.write_archive(archive)
            candidate["bundle_sha256"] = hashlib.sha256(b"different bundle").hexdigest()
            with self.assertRaisesRegex(verifier.Failure, "^nova_candidate_member_digest_mismatch$"):
                nova.check_candidate(verifier, archive, candidate)

    def test_candidate_rejects_link_or_duplicate_member(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory).resolve() / "nova.tgz"
            for invalid_member in ("link", "duplicate"):
                with self.subTest(invalid_member=invalid_member):
                    candidate = self.write_archive(archive, invalid_member=invalid_member)
                    with self.assertRaisesRegex(verifier.Failure, "^nova_candidate_member_not_regular$"):
                        nova.check_candidate(verifier, archive, candidate)

    @staticmethod
    def write_archive(path, *, invalid_member=None):
        entry = "scripts/bin-wrapper.mjs"
        wrapper = b"wrapper fixture"
        bundle = b"bundle fixture"
        with tarfile.open(path, "w:gz") as archive:
            member = tarfile.TarInfo(f"package/{entry}")
            if invalid_member == "link":
                member.type = tarfile.SYMTYPE
                member.linkname = "../dist/cli.js"
                archive.addfile(member)
            else:
                member.size = len(wrapper)
                archive.addfile(member, io.BytesIO(wrapper))
                if invalid_member == "duplicate":
                    archive.addfile(member, io.BytesIO(wrapper))
            member = tarfile.TarInfo("package/dist/cli.js")
            member.size = len(bundle)
            archive.addfile(member, io.BytesIO(bundle))
        return {
            "size": path.stat().st_size,
            "archive_sha256": verifier.sha256(path),
            "entry": entry,
            "entry_sha256": hashlib.sha256(wrapper).hexdigest(),
            "bundle_sha256": hashlib.sha256(bundle).hexdigest(),
        }
