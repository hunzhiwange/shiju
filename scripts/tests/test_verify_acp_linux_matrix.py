import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_linux_matrix as matrix


class LinuxMatrixTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.evidence = self.root / "linux"
        self.evidence.mkdir()
        self.path = self.root / "matrix.md"
        self.candidate = "1" * 40

    def write_matrix(self, *rows, archs=matrix.ARCHITECTURES):
        headers = (*matrix.PREFIX, *archs, *matrix.SUFFIX)
        self.path.write_text(
            "| " + " | ".join(headers) + " |\n"
            + "| " + " | ".join("---" for _ in headers) + " |\n"
            + "\n".join("| " + " | ".join(row) + " |" for row in rows),
            encoding="utf-8",
        )

    def row(self, key="codex", status="待", other="待"):
        (self.evidence / (key + ".md")).write_text("Pending\n", encoding="utf-8")
        return (f"`{key}`", "12", "2.5.0", f"[验收](linux/{key}.md)",
                status, other, "—", "逐架构取证")

    def write_json(self, arch, name, report):
        directory = self.evidence / arch
        directory.mkdir(exist_ok=True)
        path = directory / (name + ".json")
        path.write_text(json.dumps(report), encoding="utf-8")
        return path

    def run_audit(self, keys=("codex",)):
        return matrix.audit(self.path, self.evidence, keys, self.candidate)

    def test_missing_registry_key(self):
        self.write_matrix(self.row())
        with self.assertRaisesRegex(matrix.MatrixError, "missing key.*qwen"):
            self.run_audit(("codex", "qwen"))

    def test_duplicate_key(self):
        row = self.row()
        self.write_matrix(row, row)
        with self.assertRaisesRegex(matrix.MatrixError, "duplicate key.*codex"):
            self.run_audit()

    def test_duplicate_architecture_header(self):
        self.write_matrix(self.row(), archs=("x86_64", "x86_64"))
        with self.assertRaisesRegex(matrix.MatrixError, "architecture"):
            self.run_audit()

    def test_unverified_pass_is_rejected(self):
        self.write_matrix(self.row(status="待 installation=通"))
        with self.assertRaisesRegex(matrix.MatrixError, "missing reviewed evidence"):
            self.run_audit()

    def test_duplicate_architecture_from_copied_report(self):
        self.write_matrix(self.row())
        self.write_json("aarch64", "codex", {"agent": "codex", "architecture": "x86_64"})
        with self.assertRaisesRegex(matrix.MatrixError, "report key or architecture"):
            self.run_audit()

    def test_pending_valid_matrix_has_no_release(self):
        self.write_matrix(self.row(other="阻"))
        summary = self.run_audit()
        for arch in matrix.ARCHITECTURES:
            self.assertEqual(summary["architectures"][arch]["available"], 0)
            self.assertEqual(summary["architectures"][arch]["restricted"], 1)
            self.assertFalse(summary["architectures"][arch]["release_ready"])

    def test_lifecycle_claim_must_be_scoped_to_one_source(self):
        with self.assertRaisesRegex(matrix.MatrixError, "specify a model source"):
            matrix.parse_status("待 skill=通")
        row = matrix.parse_status("待 skill@session_model=阻")
        self.assertEqual(row["skill@cli_local"], "待")
        self.assertEqual(row["skill@session_model"], "阻")

    def test_fixture_review_is_rejected(self):
        self.write_matrix(self.row(status="待 installation=通"))
        raw = self.write_json("x86_64", "codex", {"agent": "codex", "architecture": "x86_64"})
        self.write_json("x86_64", "codex.review", {
            "architecture": "x86_64", "candidate_commit": self.candidate, "native": True,
            "execution": "fixture", "report_sha256": matrix.sha256(raw),
        })
        with self.assertRaisesRegex(matrix.MatrixError, "formal_gateway"):
            self.run_audit()

    def test_native_install_does_not_verify_model_or_mounts(self):
        phases = {
            "installation": {"status": "passed", "assertions": 3, "gateway_requests": 2,
                             "effects": 1, "rejections": 0},
            "session_model": {"status": "blocked"},
            "mounts": {"status": "blocked"},
        }
        for capability in ("session_model", "skill", "mcp"):
            with self.subTest(capability=capability):
                with self.assertRaisesRegex(matrix.MatrixError, "phase did not pass"):
                    matrix.check_observation(capability, "通", phases, {})

    def test_production_readback_required_for_session_model(self):
        phases = {
            "session_model": {"status": "passed", "assertions": 3, "gateway_requests": 3,
                              "effects": 1, "rejections": 0, "upstream": "loopback"},
        }
        route = {"entrypoint": "/redacted/adapter", "version": "1.2.3", "sha256": "a" * 64,
                 "source": "session_model", "upstream": "loopback", "checks": ["model_request"]}
        with self.assertRaisesRegex(matrix.MatrixError, "capability_readback"):
            matrix.check_observation("session_model", "通", phases, route)

    def test_explicit_managed_run_cannot_override_public_capability_denial(self):
        raw = self.write_json("x86_64", "iflow-capabilities", {
            "endpoint": "/v1/acp-model-source/iflow", "http_status": 200,
            "response": {"model_source_capabilities": [
                {"source": "session_model", "status": "unsupported_cli"},
            ]},
        })
        route = {"capability_receipt": {
            "report": raw.name, "report_sha256": matrix.sha256(raw),
            "passed": True, "exit_code": 0, "assertions": 1,
        }}
        with self.assertRaisesRegex(matrix.MatrixError, "formal capability still denies"):
            matrix.verify_managed_readback(raw.parent, "iflow", route)

    def test_reviewed_install_only_is_valid_and_still_restricted(self):
        self.write_matrix(self.row(status="待 installation=通"))
        phase = {"status": "blocked", "assertions": 0, "gateway_requests": 0,
                 "effects": 0, "rejections": 0}
        phases = {name: phase.copy() for name in matrix.PHASES}
        phases["installation"].update(status="passed", assertions=3, gateway_requests=2, effects=1)
        adapter = {"version": "2.5.0", "sha256": "a" * 64, "entrypoint": "/redacted/codex-acp"}
        driver = matrix.DRIVERS / "codex_linux_acceptance.py"
        run = self.write_json("x86_64", "codex", {
            "agent": "codex", "architecture": "x86_64", "glibc": "2.35",
            "binaries": {role: adapter for role in matrix.BINARIES},
            "source": {"harness_sha256": matrix.sha256(Path(matrix.harness.__file__)),
                       "driver_sha256": matrix.sha256(driver)},
            "phases": phases, "passed": False, "exit_code": 1, "gateway_cleanup": "passed",
            "assertions": 3, "error": {"category": "incomplete_acceptance"},
        })
        receipt = self.write_json("x86_64", "codex-install", {"installation": "passed"})
        self.write_json("x86_64", "codex.review", {
            "candidate_commit": self.candidate, "architecture": "x86_64", "native": True,
            "execution": "formal_gateway", "report_sha256": matrix.sha256(run),
            "observations": {"installation": {
                **adapter, "checks": ["install_or_discover", "runtime_identity"],
                "receipt": {"report": receipt.name, "report_sha256": matrix.sha256(receipt),
                            "passed": True, "exit_code": 0, "assertions": 3},
            }},
        })
        result = self.run_audit()["architectures"]
        self.assertEqual(result["x86_64"]["capabilities"]["installation"]["通"], 1)
        self.assertEqual(result["aarch64"]["capabilities"]["installation"]["通"], 0)
        self.assertEqual(result["x86_64"]["restricted"], 1)
        self.assertFalse(result["x86_64"]["release_ready"])
        receipt.write_text("changed", encoding="utf-8")
        with self.assertRaisesRegex(matrix.MatrixError, "receipt digest mismatch"):
            self.run_audit()


if __name__ == "__main__":
    unittest.main()
