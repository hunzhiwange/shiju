import hashlib
from contextlib import contextmanager
import io
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import goose


class Gateway:
    query = "?directory=fixture"

    def __init__(self, *, exposed=None, accepted=None, wrong_reason=False):
        self.exposed = exposed
        self.accepted = accepted
        self.wrong_reason = wrong_reason
        self.selections = []

    def new_session(self):
        return "goose-fixture"

    def request(self, route, body=None, method=None):
        if route == "/acp-model-source/goose":
            capabilities = [
                {"source": source, "status": "supported"} if source == self.exposed else
                {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
                for source in goose.SOURCES
            ]
            return json.dumps({"connected": False, "model_source_capabilities": capabilities})
        assert route == "/session/goose-fixture/acp-model-source" + self.query
        assert method == "PUT" and body["agent"] == "goose"
        source = body["selection"]["source"]
        self.selections.append(body["selection"])
        if source == self.accepted:
            return "{}"
        reason = "Model is unavailable" if self.wrong_reason else goose.NO_MODEL_SOURCE
        raise HTTPError(route, 400, "Bad Request", None,
                        io.BytesIO(json.dumps({"error": reason}).encode()))


def check(condition, category):
    if not condition:
        raise AssertionError(category)


class GooseWindowsProbeTests(unittest.TestCase):
    def stock_fixture(self, root, *, architecture="x64", version=None, flag_status=2,
                      remaining=0, timeout=False):
        context = SimpleNamespace(root=root, workspace=root / "workspace", env={},
                                  architecture="x64", _report={"goose_install": {}})
        children = []

        @contextmanager
        def native_process(command, cwd, env, log, receipt):
            self.assertEqual(cwd, context.workspace)
            self.assertEqual(env, {"GOOSE_PATH_ROOT": str(root / "goose-stock"),
                                   "GOOSE_DISABLE_KEYRING": "true"})
            is_version = command[1:] == ["--version"]
            if not is_version:
                self.assertEqual(command[1:], ["acp", "--shiju-model-source"])
            self.assertEqual(command[0], str(root / "goose.exe"))
            log.write_text((version if version is not None else f"goose {goose.VERSION}")
                           if is_version else "unexpected argument '--shiju-model-source'",
                           encoding="utf-8")
            status = 0 if is_version else flag_status
            child = Mock(handle=object())
            child.wait = Mock(return_value=status, side_effect=TimeoutError if timeout else None)
            children.append(child)
            try:
                yield child, None
            finally:
                receipt.update(remaining_processes=remaining, job_terminated=timeout,
                               process_exit_code=1 if timeout else status)

        verifier = SimpleNamespace(check=check, native_process=native_process,
                                   native_architecture=Mock(return_value=architecture))
        return context, verifier, children

    def test_stock_process_identity_and_cleanup_are_recorded_for_both_commands(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            context, verifier, children = self.stock_fixture(root)
            goose.verify_stock_entry(context, verifier, root / "goose.exe")
            self.assertEqual(verifier.native_architecture.call_count, 2)
            for child in children:
                child.wait.assert_called_once_with(timeout=15)
            self.assertEqual(context._report["goose_install"], {
                "version_process": {"architecture": "x64", "remaining_processes": 0,
                                    "job_terminated": False, "process_exit_code": 0},
                "version_exit_code": 0,
                "flag_process": {"architecture": "x64", "remaining_processes": 0,
                                 "job_terminated": False, "process_exit_code": 2},
                "flag_exit_code": 2,
            })

    def test_wrong_process_architecture_is_rejected_before_waiting(self):
        for architecture in ("arm64", "private-unexpected-value"):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                context, verifier, children = self.stock_fixture(root, architecture=architecture)
                with self.assertRaisesRegex(AssertionError, "goose_stock_process_architecture_mismatch"):
                    goose.verify_stock_entry(context, verifier, root / "goose.exe")
                children[0].wait.assert_not_called()
                observed = context._report["goose_install"]["version_process"]
                self.assertEqual(observed["architecture"],
                                 "arm64" if architecture == "arm64" else "unexpected")
                self.assertEqual(observed["remaining_processes"], 0)
                self.assertEqual(len(children), 1)

    def test_stock_failures_retain_cleanup_evidence_without_recording_cli_output(self):
        cases = [
            ({"version": "private-invalid-version"}, "goose_stock_version_unverified", "version"),
            ({"flag_status": 0}, "goose_stock_managed_flag_differs", "flag"),
            ({"remaining": 1}, "goose_stock_cleanup_unverified", "version"),
        ]
        for options, reason, phase in cases:
            with self.subTest(reason=reason), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                context, verifier, _ = self.stock_fixture(root, **options)
                with self.assertRaisesRegex(AssertionError, reason):
                    goose.verify_stock_entry(context, verifier, root / "goose.exe")
                observed = context._report["goose_install"][phase + "_process"]
                self.assertEqual(observed["remaining_processes"], options.get("remaining", 0))
                self.assertNotIn("private-invalid-version", json.dumps(context._report))
                self.assertNotIn(str(root), json.dumps(context._report))

    def test_stock_timeout_retains_job_cleanup_evidence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            context, verifier, children = self.stock_fixture(root, timeout=True)
            with self.assertRaises(TimeoutError):
                goose.verify_stock_entry(context, verifier, root / "goose.exe")
            observed = context._report["goose_install"]["version_process"]
            self.assertTrue(observed["job_terminated"])
            self.assertEqual(observed["remaining_processes"], 0)
            self.assertEqual(len(children), 1)

    def test_install_instructions_report_the_reviewed_architecture(self):
        for architecture, available in (("x64", True), ("arm64", False)):
            with self.subTest(architecture=architecture):
                instructions = {"supported": available, "commands": []}
                if not available:
                    instructions["unavailable_reason"] = goose.NO_ARTIFACT
                request = Mock(return_value=json.dumps(instructions))
                context = SimpleNamespace(architecture=architecture, request=request)
                goose.verify_install_capability(context, check)
                request.assert_called_once_with(goose.INSTALL)
                instructions["unavailable_reason"] = "unexpected"
                request.return_value = json.dumps(instructions)
                with self.assertRaisesRegex(AssertionError, "goose_install_capability_mismatch"):
                    goose.verify_install_capability(context, check)

    def test_diagnostic_uses_private_config_and_records_only_known_statuses(self):
        root = Path("fixture")
        entry = root / "goose.exe"
        request = Mock()
        report = {"goose_install": {}}
        context = SimpleNamespace(root=root, request=request, _report=report)
        for status in ("connected", "authentication_required"):
            with self.subTest(status=status):
                request.reset_mock()
                request.return_value = json.dumps(status)
                goose.verify_stock_diagnostic(context, check, entry)
                request.assert_called_once_with(goose.DIAGNOSTIC, {
                    "command": str(entry), "args": ["acp"],
                    "env": {"GOOSE_PATH_ROOT": str(root / "goose-stock"),
                            "GOOSE_DISABLE_KEYRING": "true"},
                })
                self.assertEqual(report["goose_install"]["diagnostic"], status)
        for status, recorded in (("timed_out", "timed_out"), ({"error": "private"}, "unexpected")):
            with self.subTest(status=status):
                request.return_value = json.dumps(status)
                with self.assertRaisesRegex(AssertionError, "goose_stock_initialize_failed"):
                    goose.verify_stock_diagnostic(context, check, entry)
                self.assertEqual(report["goose_install"]["diagnostic"], recorded)

    def test_tamper_fixture_is_restored_when_installer_accepts_a_bad_digest(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            config = root / "config"
            name = "goose-package/goose.exe"
            entry = config / "acp-runtime/windows" / f"goose-{goose.VERSION}-x86_64" / name
            original = b"private fixture executable"
            expected = hashlib.sha256(original).hexdigest()

            def request(route):
                if route == goose.DEFAULTS:
                    return json.dumps({goose.AGENT: {"command": str(entry), "args": ["acp"]}})
                self.assertEqual(route, goose.INSTALLED)
                return json.dumps({goose.AGENT: entry.is_file() and entry.read_bytes() == original})

            def install(_url, route, _token, *, method, timeout):
                self.assertEqual((route, method, timeout), (goose.INSTALL + "?report=true", "POST", 310))
                if not entry.exists():
                    entry.parent.mkdir(parents=True)
                    entry.write_bytes(original)
                    return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                return json.dumps({"success": True, "steps": []})

            context = SimpleNamespace(root=root, env={"VIBEWINDOW_CONFIG_DIR": str(config)},
                                      request=request, url="gateway", token="fixture",
                                      architecture="x64", _report={})
            verifier = SimpleNamespace(check=check, linked=lambda _: False,
                                       pe_architecture=lambda _: "x64", http_body=install,
                                       sha256=lambda path: hashlib.sha256(path.read_bytes()).hexdigest())
            with self.assertRaisesRegex(AssertionError, "goose_tampered_install_not_rejected"):
                goose.verify_install(context, verifier, {
                    "bin": name, "files": {name: expected}, "archive_sha256": "fixture",
                })
            self.assertEqual(entry.read_bytes(), original)

    def test_both_source_selections_must_be_rejected(self):
        gateway = Gateway()
        goose.verify_model_gates(gateway, check)
        self.assertEqual(gateway.selections, [
            {"source": "cli_local"},
            {"source": "session_model", "model": "goose-fixture/goose-windows"},
        ])

    def test_probe_rejects_either_premature_advertisement(self):
        for source in goose.SOURCES:
            with self.subTest(source=source):
                with self.assertRaisesRegex(AssertionError, "goose_unreviewed_model_source_advertised"):
                    goose.verify_model_gates(Gateway(exposed=source), check)

    def test_probe_rejects_success_and_unrelated_bad_request(self):
        for source in goose.SOURCES:
            with self.subTest(source=source):
                with self.assertRaisesRegex(AssertionError, f"goose_{source}_selection_not_rejected"):
                    goose.verify_model_gates(Gateway(accepted=source), check)
        with self.assertRaisesRegex(AssertionError, "goose_cli_local_selection_not_rejected"):
            goose.verify_model_gates(Gateway(wrong_reason=True), check)
