import contextlib
import copy
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import check_acp_windows_matrix as checker


CANDIDATE = "a" * 40
KEY = "glm-acp-agent"
MATRIX = checker.ROOT / "docs/dev/acp/windows/matrix.json"


def checks(names):
    return {
        name: {"exit_code": 0, "assertions": 2, "observation_id": f"{index:020x}"}
        for index, name in enumerate(names, start=1)
    }


def pe(arch):
    prefix = bytearray(64)
    prefix[:2] = b"MZ"
    struct.pack_into("<I", prefix, 60, len(prefix))
    machine = {"x64": 0x8664, "arm64": 0xAA64}[arch]
    return prefix + struct.pack("<4sHHIIIHHH", b"PE\0\0", machine, 0, 0, 0, 0, 112, 2, 0x20B)


class WindowsMatrixTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.initial = checker.read_json(MATRIX)

    def write_json(self, file, data):
        path = self.root / file
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data), encoding="utf-8")
        return {"file": path.name, "sha256": checker.sha256(path)}

    def cell(self, matrix, arch="x64"):
        return next(row for row in matrix["agents"] if row["key"] == KEY)["architectures"][arch]

    def audit(self, matrix, keys=(KEY,), candidate=CANDIDATE):
        return checker.audit(matrix, self.root, keys, candidate)

    def native(self, arch):
        return {
            "candidate_commit": CANDIDATE, "schema": 1, "platform": "windows",
            "architecture": arch, "native": True, "windows_build": 26100,
            "rust_host": checker.ARCHITECTURES[arch],
        }

    def package(self, arch, kind):
        directory = self.root / arch
        directory.mkdir(exist_ok=True)
        artifact = directory / f"ShiJu-dist.{kind}"
        binary = directory / "shiju.exe"
        binary.write_bytes(pe(arch))
        if kind == "zip":
            with ZipFile(artifact, "w") as archive:
                for name in ("shi-ju.exe", "vw-webview.exe", "shiju.exe", "acp.exe"):
                    archive.writestr(name, binary.read_bytes())
        else:
            artifact.write_bytes(bytes.fromhex("d0cf11e0a1b11ae1") + arch.encode())
        review = {
            **self.native(arch), "execution": "installed_package", "format": kind,
            "gateway_sha256": checker.sha256(binary),
            "artifact": {"file": artifact.name, "sha256": checker.sha256(artifact)},
            "checks": checks(checker.PACKAGE_CHECKS[kind]),
        }
        self.write_json(f"{arch}/{kind}.review.json", review)
        return review["gateway_sha256"]

    def probe(self, arch, boundary, gateway, source):
        transport = "stdio"
        turns = {}
        # Each invocation uses a distinct range for its redacted session and call IDs.
        start = 1000 * (1 + list(checker.ARCHITECTURES).index(arch)) + 100 * (
            2 * checker.MODEL_SOURCES.index(source) + checker.BOUNDARIES.index(boundary)
        )
        for index, phase in enumerate(checker.PHASES):
            roles = ["native", "native_read"]
            if phase in ("mounted", "rejected"):
                roles.extend(("selected", "selected_read", "mcp"))
            turns[phase] = {
                "done": 1, "errors": 0, "model_source": source,
                "model_requests": len(roles) + 1, "mcp_calls": int(phase == "mounted"),
                "mcp_decisions": {"mounted": ["once"], "rejected": ["reject"]}.get(phase, []),
                "session": f"{start:020x}",
                "calls": {role: f"{start + 10 * index + i:020x}" for i, role in enumerate(roles, 1)},
            }
        return {
            "schema": 1, "stage": "complete", "first_failure": None, "exit_code": 0,
            "windows_build": 26100, "architecture": arch, "model": boundary, "agent": KEY,
            "probe_sha256": checker.sha256(checker.PROBES / "glm_acp_agent.py"),
            "gateway": {"sha256": gateway, "version": "1.2.3", "job_terminated": True,
                        "remaining_processes": 0, "process_exit_code": 1},
            "adapters": [{"architecture": arch, "version": "1.2.3", "sha256": "b" * 64}],
            "mcp_transport": transport, "turn_count": len(turns), "turns": turns,
        }

    def complete(self):
        matrix = copy.deepcopy(self.initial)
        matrix["agents"] = [row for row in matrix["agents"] if row["key"] == KEY]
        matrix["release"] = dict.fromkeys(checker.RELEASE, "passed")
        for arch in checker.ARCHITECTURES:
            gateway = self.package(arch, "zip")
            self.package(arch, "msi")
            cell = self.cell(matrix, arch)
            cell["first_gap"] = None
            cell["capabilities"] = dict.fromkeys(checker.CHECKS, "passed")
            cell["capabilities"]["authenticated_host"] = "upstream_not_applicable"
            observations = {}
            for capability, status in cell["capabilities"].items():
                observation = {"status": status, "checks": checks(checker.CHECKS[capability])}
                if status == "upstream_not_applicable":
                    observation["upstream_contract"] = {"version": "1.2.3", "basis": "ordinary ACP"}
                    observation["checks"] = checks(("formal_gateway_rejection_or_omission",))
                elif capability in checker.MODEL_SOURCES:
                    observation["models"] = {}
                    for boundary in checker.BOUNDARIES:
                        path = f"{arch}/{KEY}/{capability}-{boundary}.json"
                        raw = self.probe(arch, boundary, gateway, capability)
                        observation["models"][boundary] = {
                            "report": self.write_json(path, raw),
                            "checks": checks(checker.PROFILE_CHECKS),
                        }
                observations[capability] = observation
            self.write_json(f"{arch}/{KEY}/acceptance.review.json", {
                **self.native(arch), "agent": KEY, "execution": "formal_gateway", "package": "msi",
                "gateway_sha256": gateway, "observations": observations,
                "harness_sha256": checker.sha256(checker.ROOT / "scripts/verify_acp_windows.py"),
            })
        self.write_json("macos/gateway.review.json", {
            "candidate_commit": CANDIDATE, "schema": 1, "platform": "macos",
            "architecture": "arm64", "native": True, "execution": "gateway_workbench",
            "gateway_sha256": "b" * 64, "checks": checks(checker.MACOS_CHECKS),
        })
        return matrix

    def rewrite_probe(self, change):
        directory = f"x64/{KEY}"
        review_file = f"{directory}/acceptance.review.json"
        review = checker.read_json(self.root / review_file)
        model = review["observations"]["cli_local"]["models"]["real"]
        raw = checker.read_json(self.root / directory / model["report"]["file"])
        change(raw)
        model["report"] = self.write_json(f"{directory}/cli_local-real.json", raw)
        self.write_json(review_file, review)

    def test_initial_matrix_covers_current_registry_with_gaps(self):
        result = self.audit(self.initial, keys=checker.canonical_keys(), candidate=None)
        self.assertEqual(result["keys"], 42)
        self.assertEqual(result["native_cells"], 84)
        self.assertEqual(result["cells_by_architecture"], {"x64": 42, "arm64": 42})
        self.assertGreater(result["unresolved_required_capabilities"], 0)
        self.assertEqual(result["capabilities"]["passed"], 0)
        self.assertFalse(result["release_ready"])
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(checker.main(["--matrix", str(MATRIX)]), 0)
            self.assertEqual(checker.main(["--matrix", str(MATRIX), "--strict"]), 1)

    def test_missing_and_duplicate_keys(self):
        cases = {
            "missing canonical keys": self.initial["agents"][1:],
            "duplicate matrix key": self.initial["agents"] + self.initial["agents"][:1],
        }
        for message, rows in cases.items():
            with self.subTest(message=message), self.assertRaisesRegex(checker.MatrixError, message):
                self.audit({**self.initial, "agents": rows}, keys=checker.canonical_keys())

    def test_swapped_architecture_label(self):
        self.cell(self.initial)["architecture"] = "arm64"
        with self.assertRaisesRegex(checker.MatrixError, "wrong native architecture"):
            self.audit(self.initial, keys=checker.canonical_keys())

    def test_duplicate_json_fields_are_rejected(self):
        path = self.root / "duplicate.json"
        path.write_text('{"architecture":"x64","architecture":"arm64"}', encoding="utf-8")
        with self.assertRaisesRegex(checker.MatrixError, "duplicate JSON field"):
            checker.read_json(path)

    def test_complete_candidate_with_distinct_model_profiles(self):
        result = self.audit(self.complete())
        self.assertEqual(result["verified_model_runs"], {"loopback": 4, "real": 4})
        self.assertEqual(result["unresolved_required_capabilities"], 0)
        self.assertTrue(result["release_ready"])

    def test_stale_candidate_or_changed_harness_is_rejected(self):
        matrix = self.complete()
        with self.assertRaisesRegex(checker.MatrixError, "candidate commit mismatch"):
            self.audit(matrix, candidate="c" * 40)
        path = f"x64/{KEY}/acceptance.review.json"
        review = checker.read_json(self.root / path)
        review["harness_sha256"] = "c" * 64
        self.write_json(path, review)
        with self.assertRaisesRegex(checker.MatrixError, "stale Windows harness"):
            self.audit(matrix)

    def test_reused_raw_digest_and_relabelled_run_are_rejected(self):
        matrix = self.complete()
        path = f"x64/{KEY}/acceptance.review.json"
        review = checker.read_json(self.root / path)
        models = review["observations"]["cli_local"]["models"]
        real = models["real"]["report"]
        models["real"]["report"] = models["loopback"]["report"]
        self.write_json(path, review)
        with self.assertRaisesRegex(checker.MatrixError, "reused evidence digest"):
            self.audit(matrix)
        models["real"]["report"] = real
        self.write_json(path, review)

        loopback = checker.read_json(self.root / f"x64/{KEY}/cli_local-loopback.json")
        self.rewrite_probe(lambda raw: raw.update(turns=loopback["turns"]))
        with self.assertRaisesRegex(checker.MatrixError, "reused probe session or tool IDs"):
            self.audit(matrix)

    def test_wrong_architecture_or_blocked_run_cannot_pass(self):
        matrix = self.complete()
        for change, message in (
            ({"architecture": "arm64"}, "probe identity"),
            ({"first_failure": {"stage": "probe", "category": "blocked"}}, "did not finish"),
            ({"gateway": {}}, "gateway identity"),
            ({"turn_count": 1, "turns": {"initialize": {}}}, "missing four-turn probe"),
        ):
            with self.subTest(change=change):
                self.rewrite_probe(lambda raw: raw.update(change))
                with self.assertRaisesRegex(checker.MatrixError, message):
                    self.audit(matrix)
                matrix = self.complete()

    def test_required_checks_cannot_be_marked_upstream_not_applicable(self):
        matrix = self.complete()
        self.cell(matrix)["capabilities"]["permissions"] = "upstream_not_applicable"
        with self.assertRaisesRegex(checker.MatrixError, "required check cannot be marked"):
            self.audit(matrix)

    def test_upstream_exemption_requires_observed_rejection(self):
        matrix = self.complete()
        path = f"x64/{KEY}/acceptance.review.json"
        review = checker.read_json(self.root / path)
        review["observations"]["authenticated_host"]["checks"] = {}
        self.write_json(path, review)
        with self.assertRaisesRegex(checker.MatrixError, "unexpected fields"):
            self.audit(matrix)

    def test_real_model_requires_permission_profile_and_mounted_result(self):
        matrix = self.complete()
        path = f"x64/{KEY}/acceptance.review.json"
        review = checker.read_json(self.root / path)
        profile = review["observations"]["cli_local"]["models"]["real"]["checks"]
        del profile["revoke"]
        self.write_json(path, review)
        with self.assertRaisesRegex(checker.MatrixError, "unexpected fields"):
            self.audit(matrix)
        matrix = self.complete()
        self.rewrite_probe(lambda raw: raw["turns"]["mounted"].update(mcp_calls=0))
        with self.assertRaisesRegex(checker.MatrixError, "unexpected downstream MCP count"):
            self.audit(matrix)

    def test_employee_requires_same_authenticated_session_and_stop(self):
        gateway = "b" * 64
        report = self.probe("arm64", "real", gateway, "cli_local")
        report.update(agent="employee-acp", turns={}, turn_count=3, employee={
            "authenticated_host_diagnostics": True,
            "turns": {
                phase: {"session": "1" * 20, "acp_session": "2" * 20,
                        "cancelled": phase == "stopped"}
                for phase in ("authenticated", "reconnected", "stopped")
            },
        })
        digest = checker.sha256(checker.PROBES / "employee_acp.py")
        report["probe_sha256"] = digest
        arguments = ("employee-acp", "arm64", "authenticated_host", "real", gateway, digest)
        self.assertEqual(checker.verify_probe(report, *arguments), {"1" * 20, "2" * 20})
        report["employee"]["turns"]["reconnected"]["acp_session"] = "3" * 20
        with self.assertRaisesRegex(checker.MatrixError, "continuity"):
            checker.verify_probe(report, *arguments)

    def test_package_digest_and_macos_compatibility_are_required(self):
        matrix = self.complete()
        matrix["release"]["macos"] = "pending_environment"
        self.assertFalse(self.audit(matrix)["release_ready"])
        (self.root / "arm64/ShiJu-dist.msi").write_bytes(b"invalid")
        with self.assertRaisesRegex(checker.MatrixError, "digest mismatch"):
            self.audit(matrix)


if __name__ == "__main__":
    unittest.main()
