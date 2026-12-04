"""Round 45 fixture checks; never start a gateway, supplier or VM."""
import inspect
from io import BytesIO
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import auggie_linux_acceptance as acceptance
from acp_skill_coexistence.probes import auggie_qemu45 as fixture


class Round45Tests(unittest.TestCase):
    def test_gateway_load_requires_the_current_start_and_emits_safe_counters(self):
        with tempfile.TemporaryDirectory() as temporary:
            proc = Path(temporary)
            process = proc / "103"
            process.mkdir()
            fields = ["0"] * 20
            fields[0], fields[11], fields[12], fields[19] = "R", "425", "175", "500"
            (process / "stat").write_text("103 (gateway name) " + " ".join(fields))
            (process / "io").write_text("rchar: 31\nread_bytes: 25\nprivate_field: 900\n")
            (proc / "uptime").write_text("19 22\n")
            with patch.object(fixture.os, "sysconf", return_value=100):
                self.assertIsNone(fixture.gateway_load_sample(proc, 103, 499, include_io=True))
                self.assertEqual(fixture.gateway_load_sample(proc, 103, 500, include_io=True), {
                    "pid": 103, "start": 500, "elapsed_seconds": 14.0, "cpu_seconds": 6.0,
                    "io": {"rchar": 31, "read_bytes": 25},
                })

    def test_cpu_sampling_continues_immediately_after_gateway_restarts(self):
        samples, last_seen = [], {}
        old = {"pid": 103, "start": 500, "elapsed_seconds": 1431.9}
        replacement = {"pid": 103, "start": 1800, "elapsed_seconds": 0.5}
        self.assertTrue(fixture.record_gateway_cpu(samples, last_seen, old))
        self.assertFalse(fixture.record_gateway_cpu(samples, last_seen, dict(old, elapsed_seconds=1433.0)))
        self.assertTrue(fixture.record_gateway_cpu(samples, last_seen, replacement))
        self.assertFalse(fixture.record_gateway_cpu(samples, last_seen, dict(replacement, elapsed_seconds=3.0)))
        self.assertEqual(samples, [old, replacement])

    def test_review_preflight_errors_preserve_a_closed_stage(self):
        self.assertEqual(fixture.review_preflight_error_stage(
            "acp: Auggie Linux requires an authenticated workspace turn"), "turn_context_required")
        self.assertEqual(fixture.review_preflight_error_stage(
            "acp: reviewed MCP selection: PermissionDenied"), "review_denied")
        self.assertIsNone(fixture.review_preflight_error_stage("acp: unfamiliar private error"))

    def test_admitted_gateway_session_failures_have_distinct_closed_labels(self):
        for error, stage in (
            ("Auggie Linux ACP project does not match the admitted session", "admitted_project_mismatch"),
            ("Reviewed MCP gateway session ownership is unavailable", "review_owner_unavailable"),
            ("Cannot establish reviewed MCP session ownership", "review_owner_unavailable"),
            ("Reviewed MCP session ownership mismatch", "review_owner_mismatch"),
        ):
            with self.subTest(stage=stage):
                self.assertEqual(fixture.review_preflight_error_stage(f"acp: {error}"), stage)
        self.assertIsNone(fixture.review_preflight_error_stage("gateway session record lookup failed"))

    def test_mounted_probe_rejection_emits_only_closed_labels(self):
        probe = SimpleNamespace(pending={"step": "read_probe", "id": "private call identifier"},
                                rejected=False, failure="Auggie read approval result changed")
        self.assertEqual(fixture.mounted_probe_rejection(probe), {
            "expected_review": "approved", "pending_step": "read_probe",
            "fixture_check": "read_approval_result_mismatch",
        })
        probe.pending["step"] = "private tool name"
        probe.failure = "private fixture error"
        probe.rejected = True
        self.assertEqual(fixture.mounted_probe_rejection(probe), {
            "expected_review": "denied", "pending_step": None,
            "fixture_check": "unclassified_fixture_failure",
        })

    def test_sixth_mounted_request_checks_the_reviewed_read_before_the_counter(self):
        fixtures = {kind: {"name": kind + "-skill", "body": kind + "-body",
                           "attachment": kind + "-attachment"}
                    for kind in ("native", "selected", "unselected")}
        service = SimpleNamespace(read_nonce="fixed-read", counter_nonce="fixed-counter")
        locations = {"native": Path("/tmp/work") / acceptance.auggie.NATIVE_DIR,
                     "selected": Path("/run/shiju/skills")}
        definitions = "\n".join(json.dumps({"name": fixtures[kind]["name"],
                                            "location": str(root / fixtures[kind]["name"] / "SKILL.md")})
                                for kind, root in locations.items())

        def post(probe, body):
            raw = json.dumps(body).encode()
            handler = Mock(headers={"Authorization": "Bearer fixed-key", "Content-Length": str(len(raw))},
                           path=acceptance.auggie.MODEL_ENDPOINT, rfile=BytesIO(raw),
                           wfile=BytesIO(), server=SimpleNamespace(probe=probe, key="fixed-key"))
            acceptance.LinuxModelHandler.do_POST(handler)
            return handler

        for failure, expected in ((None, None), ("changed_id", "tool_result_id_mismatch"),
                                  ("failed_read", "read_approval_result_mismatch"),
                                  ("missing_counter", "tool_not_advertised")):
            with self.subTest(failure=failure):
                probe = acceptance.MountedProbe(fixtures, service, False)
                probe.prompt = "fixed mounted prompt"
                body = {"model": acceptance.auggie.MODEL, "stream": True,
                        "messages": [{"role": "system", "content": definitions},
                                     {"role": "user", "content": probe.prompt}],
                        "tools": [{"function": {"name": name}} for name in
                                  ("view", "read_probe_coexistence", "execution_count_coexistence")]}
                for content in ("native-body", "native-attachment", "selected-body", "selected-attachment"):
                    post(probe, body).send_response.assert_called_once_with(200)
                    body["messages"].append({"role": "tool", "tool_call_id": probe.pending["id"],
                                             "content": content})
                post(probe, body).send_response.assert_called_once_with(200)
                self.assertEqual(probe.pending["name"], "read_probe_coexistence")
                body["messages"].append({"role": "tool",
                                         "tool_call_id": "other-call" if failure == "changed_id" else probe.pending["id"],
                                         "content": "denied" if failure == "failed_read" else "fixed-read:1"})
                if failure == "missing_counter":
                    body["tools"].pop()
                reply = post(probe, body)
                if expected is None:
                    reply.send_response.assert_called_once_with(200)
                    self.assertEqual(probe.pending["name"], "execution_count_coexistence")
                else:
                    reply.send_error.assert_called_once_with(422, "probe rejected model request")
                    self.assertEqual(fixture.mounted_probe_rejection(probe)["fixture_check"], expected)

    def test_review_first_keeps_real_mounts_and_both_revocations(self):
        original = inspect.getsource(acceptance.run)
        full = fixture.acceptance_driver_source(original, "full")
        targeted = fixture.acceptance_driver_source(original, "review-first")
        compile(targeted, "auggie-review-first-test", "exec")
        retained_start = '        mounts(context, query, server, target, service, policy, token)'
        self.assertEqual(targeted.split(retained_start)[1], full.split(retained_start)[1])
        self.assertIn('turn(context, "session_model", query, session, server, target)', targeted)
        for phase in ("continuation", "cancellation", "recovery"):
            self.assertNotIn(f'turn(context, "{phase}"', targeted)
            self.assertIn(f'turn(context, "{phase}"', full)
        self.assertIn('method="DELETE"', targeted)
        with self.assertRaisesRegex(ValueError, "driver contract changed"):
            fixture.acceptance_driver_source(original.replace(retained_start, ""), "review-first")

    def test_review_first_receipt_requires_both_zero_counts_and_cleanup(self):
        phases = {phase: {"status": "passed", "rejections": 1}
                  for phase in ("installation", "launch", "session_model", "mounts", "approval", "cleanup")}
        phases.update({phase: {"status": "blocked"} for phase in ("continuation", "cancellation", "recovery")})
        counts = {"transport": "stdio", "source": "reviewed_counter_service",
                  "approved": 1, "rejected": 0, "call_ids": {"approved": ["a", "b"], "rejected": ["c", "d"]}}
        report = {"phases": phases, "candidate": {"loopback_mcp": counts}, "gateway_cleanup": "passed",
                  "error": {"stage": "report", "category": "incomplete_offline_acceptance", "status": "blocked"}}
        zero = fixture.revocation_http_counts([])
        getter = fixture.revocation_http_counts([{"method": "GET"}])
        self.assertEqual(getter, {"http_requests_after_revocation": 1,
                                 "get_requests_after_revocation": 1, "post_requests_after_revocation": 0})
        mcp = {**zero, "rejection_assertion_returned": True}
        exits = [{"exit_code": 0, "still_running": False}]
        self.assertTrue(fixture.review_first_passed(report, mcp, zero, exits, []))
        self.assertFalse(fixture.review_first_passed(report, {**mcp, **getter}, zero, exits, []))
        self.assertFalse(fixture.review_first_passed(report, mcp, getter, exits, []))
        self.assertFalse(fixture.review_first_passed(report, mcp, zero, exits, [100]))
        self.assertFalse(fixture.review_first_passed({}, mcp, zero, exits, []))
        counts["call_ids"]["rejected"] = ["a", "d"]
        self.assertFalse(fixture.review_first_passed(report, mcp, zero, exits, []))

    def test_passive_catalog_intervals_compare_real_first_and_mount_posts(self):
        timeline = fixture.PassiveModelTimeline(0)
        catalog = timeline.request("GET", "/v1/models", True, "selection", 20)
        timeline.response(catalog, 200, True)
        first = timeline.request("POST", "/v1/chat/completions", True, "first_turn", 325)
        timeline.response(first, 200, True)
        later_catalog = timeline.request("GET", "/v1/models", True, "mounts_selection", 330)
        timeline.response(later_catalog, 200, True)
        mounted = timeline.request("POST", "/v1/chat/completions", True, "mounts", 332)
        timeline.response(mounted, 200, True)
        rows = timeline.snapshot()["events"]
        self.assertEqual(len(rows), 4)
        self.assertEqual([row["stage"] for row in rows],
                         ["selection", "first_turn", "mounts_selection", "mounts"])
        self.assertEqual(first["seconds_since_previous_successful_models_get"], 305)
        self.assertTrue(first["first_inference_post"])
        self.assertTrue(first["successful_http_response_with_catalog_gap_over_300_seconds"])
        self.assertEqual(later_catalog["seconds_since_previous_authenticated_models_get"], 310)
        self.assertTrue(later_catalog["successful_http_response_with_catalog_gap_over_300_seconds"])
        self.assertEqual(mounted["seconds_since_previous_successful_models_get"], 2)
        self.assertFalse(mounted["first_inference_post"])

    def test_failed_catalog_response_never_becomes_a_successful_catalog_reference(self):
        timeline = fixture.PassiveModelTimeline(0)
        denied = timeline.request("GET", "/v1/models", True, "selection", 0)
        timeline.response(denied, 403, True)
        incomplete = timeline.request("GET", "/v1/models", True, "selection", 10)
        timeline.response(incomplete, 200, False)
        inference = timeline.request("POST", "/v1/chat/completions", True, "first_turn", 400)
        timeline.response(inference, 200, True)
        self.assertEqual(inference["seconds_since_previous_authenticated_models_get"], 390)
        self.assertIsNone(inference["seconds_since_previous_successful_models_get"])
        self.assertFalse(inference["successful_http_response_with_catalog_gap_over_300_seconds"])

    def test_timeline_snapshot_is_passive_and_excludes_unapproved_metadata(self):
        timeline = fixture.PassiveModelTimeline(100)
        self.assertEqual(timeline.snapshot()["events"], [])
        self.assertIsNone(timeline.request("GET", "/v1/models", False, "selection", 101))
        self.assertIsNone(timeline.request("GET", "/private-token", True, "selection", 102))
        self.assertEqual(timeline.snapshot()["events"], [])
        event = timeline.request("POST", "/v1/chat/completions", True, "private-stage", 103)
        self.assertEqual(event["stage"], "unknown")
        self.assertTrue(event["first_inference_post"])
        snapshot = timeline.snapshot()
        self.assertNotIn("private", json.dumps(snapshot))
        snapshot["events"][0]["stage"] = "outside-mutation"
        self.assertEqual(timeline.snapshot()["events"][0]["stage"], "unknown")

    def test_relay_filter_keeps_protocol_and_only_the_fixed_relay_targets(self):
        env = {"RUST_LOG": "vw_acp::protocol_boundary=debug", "untouched": "opaque"}
        fixture.enable_relay_warnings(env)
        self.assertEqual(env, {"RUST_LOG": "vw_acp::protocol_boundary=debug,vw_agent::model_relay::transport=warn,acp_model_relay_diagnostic=debug",
                               "untouched": "opaque"})

    def test_4ca_diagnostic_collects_only_actual_closed_labels_and_status(self):
        text = ('private-prefix \x1b[34macp_model_relay_diagnostic\x1b[0m: ACP model relay rejection '
                'phase="before_credential" reason="provider_missing" status=403 secret\n'
                '{"target":"acp_model_relay_diagnostic","message":"ACP model relay rejection",'
                '"phase":"after_credential","reason":"model_unavailable","status":403,"private":"secret"}\n'
                'acp_model_relay_diagnostic: ACP model relay rejection phase="request" reason="upstream_target" status=403\n')
        result = fixture.relay_diagnostic_observations(text)
        self.assertEqual(result, {"attribution": "observed", "events": [
            {"phase": "before_credential", "reason": "provider_missing", "status": 403},
            {"phase": "after_credential", "reason": "model_unavailable", "status": 403},
            {"phase": "request", "reason": "upstream_target", "status": 403}]})
        self.assertNotIn("private", json.dumps(result))
        self.assertNotIn("secret", json.dumps(result))

    def test_unknown_diagnostic_labels_do_not_claim_attribution(self):
        base = 'acp_model_relay_diagnostic: ACP model relay rejection phase="request" reason="credential" status=403'
        for text in ("", base.replace('phase="request"', 'phase="private"'),
                     base.replace('reason="credential"', 'reason="private"'),
                     base.replace("status=403", "status=200"),
                     base.replace("acp_model_relay_diagnostic", "another_target"),
                     base.replace("ACP model relay rejection", "other message")):
            self.assertEqual(fixture.relay_diagnostic_observations(text),
                             {"attribution": "unknown", "events": []})

    def test_only_closed_warning_stage_and_status_are_kept(self):
        text = ('private-prefix OpenAI relay credential resolution failed \x1b[31mstatus\x1b[0m=403 secret\n'
                '{"message":"OpenAI relay bound model validation failed","status":409,"private":"secret"}\n'
                'unknown private warning status=403\n'
                'OpenAI relay credential resolution failed status=999 private\n')
        self.assertEqual(fixture.relay_warning_observations(text), {"attribution": "observed", "events": [
            {"stage": "credential", "status": 403}, {"stage": "bound_model", "status": 409}]})
        self.assertEqual(fixture.relay_warning_observations("unknown private warning status=403"),
                         {"attribution": "unknown", "events": []})

    def test_bridge_failure_keeps_only_a_bounded_http_status(self):
        for status in (401, 403, 429, 502, 503, 504):
            self.assertEqual(fixture.bridge_http_status(
                f"private-prefix: Auggie model request failed (HTTP {status}); private-suffix"), status)
        for error in ("private-secret", "HTTP 504", "Auggie model request failed (HTTP 999)",
                      "Auggie model request failed (HTTP token)", None):
            self.assertIsNone(fixture.bridge_http_status(error))

    def test_only_pre_model_and_transport_deadlines_change(self):
        original = inspect.getsource(acceptance.turn)
        changed = fixture.round45_turn(original)
        restored = changed.replace("timeout=660)", "timeout=240)").replace(
            "deadline = time.monotonic() + 600", "deadline = time.monotonic() + 180").replace(
            "context.check(phase, time.monotonic() < (deadline if probe.round45_first_model_at is None else probe.round45_first_model_at + 180))",
            "context.check(phase, time.monotonic() < deadline)")
        self.assertEqual(restored, original)
        for bad in (original.replace("timeout=240)", "timeout=241)"), original + original):
            with self.assertRaises(ValueError):
                fixture.round45_turn(bad)

    def test_300_second_startup_keeps_stop_15_and_released_response_30(self):
        for cancel in (False, True):
            with self.subTest(cancel=cancel):
                probe = acceptance.ChatProbe()
                probe.started = Mock()
                probe.started.wait.side_effect = (False, True)
                probe.release = Mock()
                probe.requests = 1
                probe.round45_first_model_at = None
                pending = Mock()
                pending.done.return_value = False
                pending.result.return_value = 'data: {"type":"chat.error","error":"cancelled"}\n\n'
                pool = Mock()
                pool.submit.return_value = pending
                manager = Mock()
                manager.__enter__ = Mock(return_value=pool)
                manager.__exit__ = Mock(return_value=False)
                context = Mock()
                context.check.side_effect = lambda phase, condition: self.assertTrue(condition)
                summary = {"full_access": False, "agent_binding": {
                    "agent": acceptance.PROFILE, "acp_agent": "auggie"}}
                get = Mock(side_effect=([{"cancelled": True}, summary] if cancel else [summary]))
                complete = Mock()
                namespace = dict(vars(acceptance), ThreadPoolExecutor=Mock(return_value=manager),
                                 observe=Mock(), get=get, complete=complete)
                exec(compile(fixture.round45_turn(inspect.getsource(acceptance.turn)),
                             "round45-test-turn", "exec"), namespace)
                with patch.object(acceptance.time, "monotonic", side_effect=(0, 300)):
                    namespace["turn"](context, "continuation", "", "session", Mock(), {},
                                      cancel=cancel, probe=probe)
                self.assertEqual(pool.submit.call_args.kwargs["timeout"], 660)
                pending.result.assert_called_once_with(timeout=15 if cancel else 30)
                if cancel:
                    self.assertIn("/stop", get.call_args_list[0].args[2])
                    complete.assert_not_called()
                else:
                    complete.assert_called_once()

    def test_process_snapshot_records_only_current_owner_and_closed_metadata(self):
        with tempfile.TemporaryDirectory() as directory:
            proc = Path(directory)
            for pid, name in ((10, "shiju"), (11, "secret-user-name"), (12, "node")):
                root = proc / str(pid)
                root.mkdir()
                (root / "status").write_text("State:\tS (sleeping)\nNoNewPrivs:\t1\nSeccomp:\t2\nSeccomp_filters:\t2\n")
                (root / "exe").symlink_to("/private/secret/" + name)
            owner = {"pid": 10, "ppid": 1, "start": 20}
            runner = Mock()
            runner.linux_process_stat.side_effect = lambda proc, pid: owner if pid == 10 else {"pid": pid}
            def descendants(proc, pid, current):
                if pid != 11:
                    raise ValueError("foreign")
            runner.linux_descendant_chain.side_effect = descendants
            rows = fixture.process_snapshot(proc, owner, runner)
            self.assertEqual({row["pid"] for row in rows}, {10, 11})
            self.assertEqual({row["state"] for row in rows}, {"S"})
            self.assertEqual({row["executable"] for row in rows}, {"shiju", "other"})
            self.assertNotIn("secret", json.dumps(rows))
            runner.linux_process_stat.side_effect = lambda proc, pid: {"pid": pid, "start": 99}
            runner.linux_descendant_chain.side_effect = ValueError("owner reused")
            self.assertEqual(fixture.process_snapshot(proc, owner, runner), [])

    def test_first_real_request_ends_the_600_second_allowance(self):
        probe = acceptance.ChatProbe()
        probe.started = Mock()
        probe.started.wait.return_value = False
        probe.round45_first_model_at = 10
        pending = Mock()
        pending.done.return_value = False
        pool = Mock()
        pool.submit.return_value = pending
        manager = Mock()
        manager.__enter__ = Mock(return_value=pool)
        manager.__exit__ = Mock(return_value=False)
        context = Mock()
        context.check.side_effect = lambda phase, condition: self.assertTrue(condition)
        stop = Mock()
        namespace = dict(vars(acceptance), ThreadPoolExecutor=Mock(return_value=manager),
                         stop_failed_turn=stop)
        exec(compile(fixture.round45_turn(inspect.getsource(acceptance.turn)),
                     "round45-test-post-first-request", "exec"), namespace)
        with patch.object(acceptance.time, "monotonic", side_effect=(0, 300)):
            with self.assertRaises(AssertionError):
                namespace["turn"](context, "continuation", "", "session", Mock(), {}, probe=probe)
        stop.assert_called_once()
        pending.result.assert_not_called()

    def test_input_digest_failure_prevents_running_product(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "source").write_text("modified")
            args = Mock(source=root, binaries=root, source_commit="reviewed", binary_sha256=["0" * 64] * 3)
            with patch.object(fixture, "SOURCE_SHA256", {"source": "0" * 64}), \
                 patch.object(fixture, "REVIEW_SOURCE_SHA256", {"reviewed": {}}):
                with self.assertRaisesRegex(ValueError, "digest mismatch"):
                    fixture.verify_inputs(args)

    def test_exact_delivered_binary_digests_are_required_without_a9_fallback(self):
        import hashlib
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            digests = []
            for name in fixture.BINARY_ROLES:
                data = name.encode()
                (root / name).write_bytes(data)
                digests.append(hashlib.sha256(data).hexdigest())
            args = Mock(source=root, binaries=root, source_commit="reviewed", binary_sha256=digests)
            with patch.object(fixture, "SOURCE_SHA256", {}), \
                 patch.object(fixture, "REVIEW_SOURCE_SHA256", {"reviewed": {}}):
                fixture.verify_inputs(args)
                args.source_commit = "unreviewed"
                with self.assertRaisesRegex(ValueError, "Unreviewed source"):
                    fixture.verify_inputs(args)
                args.source_commit = "reviewed"
                (root / "shiju").write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError, "digest mismatch"):
                    fixture.verify_inputs(args)
                args.binary_sha256 = ["unreviewed"] * 3
                with self.assertRaisesRegex(ValueError, "reviewed delivery"):
                    fixture.verify_inputs(args)


if __name__ == "__main__":
    unittest.main()
