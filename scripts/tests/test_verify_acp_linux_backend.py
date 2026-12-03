"""Contract coverage for the Linux ACP acceptance entry point without real processes."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_linux_backend as linux


def elf_header(machine):
    header = bytearray(64)
    header[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HHI", header, 16, 3, machine, 1)
    struct.pack_into("<H", header, 52, 64)
    return header


class BinaryTests(unittest.TestCase):
    def test_elf_mismatch_fails_before_version_process(self):
        for host, other in (("x86_64", "aarch64"), ("aarch64", "x86_64")):
            with self.subTest(host=host), tempfile.TemporaryDirectory() as directory:
                executable = Path(directory) / "shiju"
                executable.write_bytes(elf_header(linux.ELF_MACHINES[other]))
                executable.chmod(0o700)
                with patch.object(linux.subprocess, "run") as run:
                    with self.assertRaisesRegex(linux.AcceptanceError, "binary_architecture_mismatch"):
                        linux.verify_binary(executable, "gateway", host, executable.parent, {})
                run.assert_not_called()

    def test_version_probe_checks_binary_identity_and_returns_only_version_and_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            executable = root / "acp"
            executable.write_bytes(elf_header(linux.ELF_MACHINES["x86_64"]))
            executable.chmod(0o700)
            env = {"HOME": str(root)}
            with patch.object(linux.subprocess, "run") as run:
                run.return_value = subprocess.CompletedProcess([], 0, stdout=b"vw-acp 0.8.10\n")
                path, binary = linux.verify_binary(executable, "acp", "x86_64", root, env)
                self.assertEqual(path, executable.resolve())
                self.assertEqual(binary, {"version": "0.8.10", "sha256": linux.sha256(path)})
                self.assertEqual(run.call_args.args[0], [str(path), "--build-version"])
                self.assertEqual(run.call_args.kwargs["env"], env)
                run.return_value.stdout = b"vw-acp 0.8.10-SECRET\n"
                with self.assertRaisesRegex(linux.AcceptanceError, "binary_version_unverified"):
                    linux.verify_binary(executable, "acp", "x86_64", root, env)


class CandidateTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.engine = self.root / "engine"
        self.engine.write_bytes(elf_header(linux.ELF_MACHINES["x86_64"]))
        self.engine.chmod(0o700)
        self.phases = {phase: dict(assertions=0, effects=0) for phase in linux.PHASES}
        self.context = linux.Context("goose", "x86_64", self.root, self.root,
                                     {"HOME": str(self.root)},
                                     {role: self.root / role for role in linux.BINARIES}, self.phases)

    def test_discovers_official_argv_and_records_native_digest(self):
        responses = (
            '{"supported":true}', '{"success":true}',
            json.dumps({"goose": {"command": str(self.engine), "args": ["acp"]}}),
            '{"goose":true}',
        )
        with patch.object(self.context, "request", side_effect=responses) as request:
            self.context.discover_candidate(self.engine, self.engine, arguments=("acp",), install=True)
        self.assertEqual(request.call_args_list[1].args,
                         ("installation", "/desktop/acp-install/goose?report=true"))
        self.assertEqual(request.call_args_list[1].kwargs["method"], "POST")
        self.assertEqual(self.context._candidate["installation"], "gateway_install")
        self.assertEqual(self.context._candidate["executable_sha256"], linux.sha256(self.engine))
        self.assertNotIn(str(self.engine), json.dumps(self.context._candidate))

    def test_installed_discovery_get_has_its_own_http_timeout(self):
        url = "http://127.0.0.1:4567/v1"
        self.context.gateway_url = url
        self.phases["installation"]["gateway_requests"] = 0
        responses = (
            '{"supported":true}', '{"success":true}',
            json.dumps({"goose": {"command": str(self.engine), "args": []}}),
            '{"goose":true}',
        )
        with patch.object(linux, "request", side_effect=responses) as request:
            self.context.discover_candidate(self.engine, self.engine, install=True)
        self.assertEqual(request.call_args_list, [
            call(url, "/desktop/acp-install/goose", None, None, extra_headers=None),
            call(url, "/desktop/acp-install/goose?report=true", None, "POST", extra_headers=None, timeout=180),
            call(url, "/global/config/acp/defaults", None, None, extra_headers=None),
            call(url, "/global/config/acp/installed", None, None, extra_headers=None, timeout=180),
        ])

    def test_loopback_model_requires_live_candidate_and_fresh_match(self):
        snapshot = {"requests": [{"authenticated": True, "model": "earlier"},
                                 {"authenticated": True, "model": "current"}], "errors": 0}
        fixture = SimpleNamespace(snapshot=lambda: snapshot)
        with self.assertRaisesRegex(linux.AcceptanceError, "assertion_failed"):
            self.context.observe_loopback_model("cli_local", fixture, after=1, model="current")
        self.context._gateway_sid = self.context._observed_gateway_sid = 42
        self.context.observe_loopback_model("cli_local", fixture, after=1, model="current")
        self.assertEqual(self.context._candidate["loopback_models"], {"cli_local": 1})
        with self.assertRaisesRegex(linux.AcceptanceError, "assertion_failed"):
            self.context.observe_loopback_model("cli_local", fixture, after=2, model="current")

    def test_candidate_process_must_belong_to_gateway_session(self):
        self.context._gateway_sid = 42
        self.context._candidate_executable = self.engine
        self.context._candidate["executable_sha256"] = linux.sha256(self.engine)
        real_stat = Path.stat

        def stat_as_candidate(path, *args, **kwargs):
            if str(path) == "/proc/32/exe":
                path = self.engine
            return real_stat(path, *args, **kwargs)

        with patch.object(linux, "owned_session_pids", return_value={32}), \
             patch.object(Path, "stat", stat_as_candidate), \
             patch.object(linux.os, "getsid", return_value=41) as session:
            with self.assertRaisesRegex(linux.AcceptanceError, "assertion_failed"):
                self.context.observe_candidate()
            session.return_value = 42
            self.context.observe_candidate()
        self.assertTrue(self.context._candidate["gateway_process"])

    def test_mcp_requires_audit_and_correlated_model_receipt(self):
        records = []
        fixture = SimpleNamespace(mount_turn=None, mount_tools={}, local_route="/v1/messages",
                                  snapshot=lambda: {"requests": records, "errors": 0})
        self.context._gateway_sid = self.context._observed_gateway_sid = 42

        @contextmanager
        def fixture_server(transport, _attachment, audit):
            yield {}
            audit.write_text(transport + "\n")

        with patch.object(self.context, "mcp_server", side_effect=fixture_server):
            with self.assertRaisesRegex(linux.AcceptanceError, "assertion_failed"):
                with self.context.loopback_mcp(fixture, transport="stdio", prompt_marker="unique",
                                               tool_name="read_probe"):
                    pass
            with self.context.loopback_mcp(fixture, transport="stdio", prompt_marker="unique",
                                           tool_name="read_probe"):
                records.append({"continued_tools": ["native", "mcp"],
                                "continued_call_ids": ["native-id", "mcp-id"]})
        self.assertEqual(self.context._candidate["loopback_mcp"],
                         {"transport": "stdio", "calls": 1, "correlated_results": 1})
        self.assertIsNone(fixture.mount_turn)


class AcceptanceTests(unittest.TestCase):
    def setUp(self):
        self.args = argparse.Namespace(agent="goose", gateway_bin=Path("/bin/shiju"),
                                       acp_bin=Path("/bin/acp"), aionrs_bin=Path("/bin/aionrs-acp"))

    @staticmethod
    def populate(context, *, skip_request=None, skip_effect=None):
        results = {}
        for phase in linux.PHASES:
            route = "/session/unsupported" if phase == "cli_local" else "/session"
            if phase == skip_request:
                route = "/global/health"
            observed = context.request(phase, route)
            if phase != skip_effect:
                if phase == "cli_local":
                    context.rejection(phase, observed == "reviewed rejection")
                else:
                    context.effect(phase, observed == "observed")
            results[phase] = {"status": "passed"}
        results["session_model"]["upstream"] = "loopback"
        results["cli_local"] = {"status": "not_supported", "reason": "unsupported_by_version"}
        return results

    def accept(self, driver, *, cleanup_error=None):
        @contextmanager
        def fake_gateway(*_args, **options):
            self.assertTrue(options["reuse_database"])
            self.assertTrue(options["verify_cleanup"])
            self.gateways.append("started")
            try:
                yield "http://127.0.0.1:4567/v1"
            finally:
                self.gateways.append("closed")
                if cleanup_error is not None:
                    raise cleanup_error

        def fake_binary(path, *_args):
            return path, {"sha256": "a" * 64, "version": "1.2.3"}

        self.gateways = []
        self.context = None

        def run(context):
            self.context = context
            return driver(context)

        def fake_request(_url, route, *_args, **_kwargs):
            return "reviewed rejection" if route == "/session/unsupported" else "observed"

        with patch.object(linux, "host_architecture", return_value=("x86_64", "2.35")), \
             patch.object(linux, "load_driver", return_value=(run, "b" * 64)), \
             patch.object(linux, "verify_binary", side_effect=fake_binary), \
             patch.object(linux, "gateway", side_effect=fake_gateway), \
             patch.object(linux, "request", side_effect=fake_request) as self.requests:
            return linux.accept(self.args)

    def test_accepts_observed_effects_supported_source_and_reviewed_rejection(self):
        original_cwd = Path.cwd()

        def driver(context):
            self.assertEqual(context.home, Path(os.environ["HOME"]))
            self.assertEqual(context.workspace, Path.cwd())
            self.assertEqual(context.acp_bin, self.args.acp_bin)
            self.assertTrue((context.root / "bin/aionrs-acp").is_symlink())
            self.assertNotIn("PROVIDER_TEST_SECRET", os.environ)
            context.start_gateway()
            return self.populate(context)

        with patch.dict(os.environ, {"PROVIDER_TEST_SECRET": "private"}):
            report = self.accept(driver)
            self.assertEqual(os.environ["PROVIDER_TEST_SECRET"], "private")
        self.assertEqual(Path.cwd(), original_cwd)
        self.assertFalse(self.context.root.exists())
        self.assertEqual(self.gateways, ["started", "closed", "started", "closed"])
        self.requests.assert_called_with("http://127.0.0.1:4567/v1", "/session", None, None,
                                         extra_headers=None)
        self.assertEqual(report["exit_code"], 0)
        self.assertTrue(report["passed"])
        self.assertEqual(report["assertions"], len(linux.PHASES))
        self.assertEqual(report["gateway_cleanup"], "passed")
        self.assertEqual(report["phases"]["session_model"]["upstream"], "loopback")
        self.assertEqual(report["phases"]["cli_local"]["status"], "not_supported")
        self.assertEqual(report["offline"], {"status": "passed", "passed": True})
        self.assertEqual(report["full"], {"status": "passed", "passed": True,
                                          "authorization_gaps": []})

    def test_offline_loopback_passes_with_separate_credential_gap(self):
        def no_credentials(context):
            results = self.populate(context, skip_effect="cli_local")
            results["cli_local"] = {"status": "blocked", "reason": "credential_unavailable"}
            return results

        report = self.accept(no_credentials)
        self.assertEqual(report["offline"], {"status": "passed", "passed": True})
        self.assertEqual(report["full"], {"status": "blocked", "passed": False,
                                          "authorization_gaps": ["cli_local"]})
        self.assertFalse(report["passed"])
        self.assertEqual(report["exit_scope"], "full")
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(report["error"]["category"], "incomplete_acceptance")

        self.args.offline_only = True
        offline = self.accept(no_credentials)
        self.assertFalse(offline["passed"])
        self.assertEqual(offline["full"], report["full"])
        self.assertEqual(offline["offline"], report["offline"])
        self.assertEqual(offline["exit_scope"], "offline")
        self.assertEqual(offline["exit_code"], 0)
        self.assertNotIn("error", offline)

    def test_offline_exit_preserves_required_phase_and_evidence_failures(self):
        self.args.offline_only = True
        cases = (
            ("cleanup", {"status": "failed"}, "failed"),
            ("cli_local", {"status": "blocked", "reason": "capability_unverified"}, "blocked"),
            ("mounts", {"status": "blocked", "reason": "credential_unavailable"}, "blocked"),
            ("session_model", {"status": "blocked", "reason": "credential_unavailable"}, "blocked"),
            ("approval", {"status": "passed"}, "failed"),
        )
        for phase, outcome, status in cases:
            def blocked_or_invalid(context):
                results = self.populate(context, skip_effect=phase)
                results["cli_local"] = {"status": "blocked", "reason": "credential_unavailable"}
                results[phase] = outcome
                return results

            with self.subTest(phase=phase):
                report = self.accept(blocked_or_invalid)
                self.assertEqual(report["offline"], {"status": status, "passed": False})
                self.assertEqual(report["exit_code"], 1)
                if phase == "approval":
                    self.assertEqual(report["error"]["category"], "missing_phase_evidence")

    def test_supplier_model_is_not_offline_evidence(self):
        self.args.offline_only = True

        def supplier_model(context):
            results = self.populate(context)
            results["session_model"]["upstream"] = "supplier"
            return results

        report = self.accept(supplier_model)
        self.assertTrue(report["full"]["passed"])
        self.assertEqual(report["offline"], {"status": "blocked", "passed": False})
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(report["error"]["category"], "incomplete_offline_acceptance")

    def test_empty_report_is_rejected_even_after_gateway_start(self):
        report = self.accept(lambda _context: {})
        self.assertEqual(report["error"]["category"], "incomplete_phase_report")
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(report["assertions"], 0)
        self.assertFalse(report["offline"]["passed"])
        self.assertEqual(self.gateways, ["started", "closed"])

    def test_candidate_mode_requires_formal_discovery(self):
        self.args.require_candidate_evidence = True
        report = self.accept(self.populate)
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(report["error"]["stage"], "installation")
        self.assertEqual(report["error"]["category"], "candidate_evidence_missing")
        self.assertEqual(report["offline"], {"status": "blocked", "passed": False})

    def test_deadline_closes_gateway_and_discards_temporary_state(self):
        def driver(_context):
            raise linux.DeadlineExceeded

        report = self.accept(driver)
        self.assertEqual(report["exit_code"], 124)
        self.assertEqual(report["error"]["category"], "deadline_exceeded")
        self.assertEqual(self.gateways, ["started", "closed"])
        self.assertFalse(self.context.root.exists())

    def test_installation_http_failure_survives_gateway_cleanup_failure(self):
        self.args.offline_only = True

        def installation_failure(context):
            self.requests.side_effect = linux.GatewayError(503, "/install", "private install payload")
            context.request("installation", "/install")

        report = self.accept(installation_failure, cleanup_error=RuntimeError("private cleanup detail"))
        self.assertEqual(report["error"], {"stage": "installation", "category": "gateway_request_failed",
                                           "status": "failed", "http_status": 503})
        self.assertEqual(report["phases"]["installation"]["reason"], "gateway_request_failed")
        self.assertEqual(report["gateway_cleanup"], "failed")
        self.assertEqual(report["gateway_cleanup_error"], {"stage": "cleanup", "status": "failed",
                                                           "category": "gateway_cleanup_failed"})
        self.assertEqual(report["phases"]["cleanup"]["reason"], "gateway_cleanup_failed")
        self.assertFalse(report["full"]["passed"])
        self.assertFalse(report["offline"]["passed"])
        self.assertEqual(report["exit_code"], 1)
        self.assertNotIn("private", json.dumps(report))
        self.assertEqual(self.gateways, ["started", "closed"])

    def test_cleanup_only_failure_blocks_an_otherwise_passing_report(self):
        report = self.accept(self.populate, cleanup_error=RuntimeError("cleanup failed"))
        self.assertEqual(report["phases"]["installation"]["status"], "passed")
        self.assertEqual(report["phases"]["cleanup"]["status"], "failed")
        self.assertEqual(report["error"], report["gateway_cleanup_error"])
        self.assertEqual(report["error"]["category"], "gateway_cleanup_failed")
        self.assertFalse(report["full"]["passed"])
        self.assertFalse(report["offline"]["passed"])
        self.assertEqual(report["exit_code"], 1)

    def test_blocked_installation_and_cleanup_failure_keep_distinct_statuses(self):
        def driver(_context):
            raise linux.AcceptanceError("artifact_unavailable", status="blocked", phase="installation")

        report = self.accept(driver, cleanup_error=RuntimeError("cleanup failed"))
        self.assertEqual(report["error"], {"stage": "installation", "status": "blocked",
                                           "category": "artifact_unavailable"})
        self.assertEqual(report["gateway_cleanup_error"]["status"], "failed")
        self.assertEqual(report["full"]["status"], "failed")
        self.assertEqual(report["offline"]["status"], "failed")
        self.assertEqual(report["exit_code"], 1)

    def test_driver_deadline_keeps_exit_124_when_cleanup_also_fails(self):
        def driver(_context):
            raise linux.DeadlineExceeded

        report = self.accept(driver, cleanup_error=RuntimeError("cleanup failed"))
        self.assertEqual(report["error"], {"stage": "driver", "status": "failed",
                                           "category": "deadline_exceeded"})
        self.assertEqual(report["gateway_cleanup_error"]["category"], "gateway_cleanup_failed")
        self.assertEqual(report["exit_code"], 124)

    def test_missing_driver_is_blocked_without_running_a_binary(self):
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(linux, "DRIVERS", Path(directory)), \
                 patch.object(linux, "host_architecture", return_value=("aarch64", "2.35")), \
                 patch.object(linux, "verify_binary") as verify_binary:
                report = linux.accept(self.args)
        self.assertEqual(report["error"], {"stage": "driver", "status": "blocked",
                                           "category": "driver_missing"})
        self.assertEqual(report["exit_code"], 1)
        verify_binary.assert_not_called()

    def test_registry_uses_canonical_names_including_internal_employee(self):
        keys = linux.canonical_keys()
        self.assertIn("goose", keys)
        self.assertIn("employee-acp", keys)
        self.assertIn("amp-acp", keys)
        self.assertNotIn("codex cli", keys)
        self.assertNotIn("Goose", keys)
        self.assertEqual(len(keys), len(set(keys)))

    def test_missing_version_queries_are_reported_before_gateway_start(self):
        def verify_binary(_path, role, *_args):
            if role == "gateway":
                return self.args.gateway_bin, {"version": "1.2.3"}
            raise linux.AcceptanceError("binary_version_unverified", status="blocked",
                                        process_exit_code=2)

        with patch.object(linux, "host_architecture", return_value=("x86_64", "2.35")), \
             patch.object(linux, "load_driver", return_value=(lambda _context: None, "b" * 64)), \
             patch.object(linux, "verify_binary", side_effect=verify_binary), \
             patch.object(linux, "gateway") as gateway:
            report = linux.accept(self.args)
        for role in ("acp", "aionrs"):
            self.assertEqual(report["binaries"][role], {"status": "blocked",
                             "reason": "binary_version_unverified", "version_exit_code": 2})
        self.assertEqual(report["exit_code"], 1)
        gateway.assert_not_called()

    def test_health_and_assertions_alone_do_not_prove_a_phase(self):
        for phase, options in (("session_model", {"skip_request": "session_model"}),
                               ("approval", {"skip_effect": "approval"})):
            with self.subTest(phase=phase):
                report = self.accept(lambda context: self.populate(context, **options))
                self.assertEqual(report["error"]["category"], "missing_phase_evidence")
                self.assertEqual(report["error"]["stage"], phase)
                self.assertEqual(report["exit_code"], 1)

    def test_real_model_source_and_missing_capability_have_distinct_statuses(self):
        def missing_source(context):
            results = self.populate(context)
            del results["session_model"]["upstream"]
            return results

        report = self.accept(missing_source)
        self.assertEqual(report["error"]["category"], "missing_model_source_evidence")
        self.assertEqual(report["exit_code"], 1)

        def missing_capability(context):
            results = self.populate(context)
            results["mounts"] = {"status": "blocked", "reason": "capability_unverified"}
            return results

        report = self.accept(missing_capability)
        self.assertEqual(report["phases"]["mounts"]["status"], "blocked")
        self.assertEqual(report["phases"]["mounts"]["reason"], "capability_unverified")
        self.assertEqual(report["exit_code"], 1)

    def test_unsupported_still_requires_evidence(self):
        report = self.accept(lambda context: self.populate(context, skip_effect="cli_local"))
        self.assertEqual(report["error"]["stage"], "cli_local")
        self.assertEqual(report["error"]["category"], "missing_phase_evidence")
        self.assertEqual(report["exit_code"], 1)

    def test_rejects_secret_fields_and_does_not_export_exception_text(self):
        secret = "NEVER_WRITE_THIS_PAYLOAD"

        def extra_fields(context):
            results = self.populate(context)
            results["installation"]["access_token"] = secret
            return results

        report = self.accept(extra_fields)
        self.assertEqual(report["error"]["category"], "unexpected_phase_fields")
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "result.json"
            linux.write_report(output, report)
            self.assertNotIn(secret, output.read_text())
            self.assertNotIn("access_token", output.read_text())
            self.assertEqual(json.loads(output.read_text())["exit_code"], 1)

        def gateway_failure(context):
            with patch.object(linux, "request",
                              side_effect=linux.GatewayError(403, "/session", secret)):
                context.request("approval", "/session")

        report = self.accept(gateway_failure)
        self.assertEqual(report["error"]["stage"], "approval")
        self.assertEqual(report["error"]["http_status"], 403)
        self.assertNotIn(secret, json.dumps(report))
        self.assertEqual(self.gateways, ["started", "closed"])


if __name__ == "__main__":
    unittest.main()
