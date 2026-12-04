import hashlib
from concurrent.futures import Future
from contextlib import contextmanager
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import verify_harn_linux_reviewed_gateway as experiment


class HarnGatewayExperimentTests(unittest.TestCase):
    def test_frozen_inputs_open_only_the_arm64_experiment(self):
        envelope, overlay, content = experiment.review_inputs()
        self.assertEqual(json.loads(content), overlay)
        self.assertEqual(overlay["experimental_snapshot_revision"], envelope["snapshot_revision"])
        for field in ("reviewed_engine_sha256", "reviewed_prebuilt_files",
                      "reviewed_install_targets", "reviewed_model_targets"):
            self.assertEqual(list(overlay[field]), [experiment.TARGET])
        self.assertFalse(envelope["production_approved"])
        self.assertFalse(envelope["gateway_executed"])

    def test_prepare_requires_fixed_source_and_leaves_an_already_open_manifest_alone(self):
        with tempfile.TemporaryDirectory() as directory:
            checkout = Path(directory).resolve()
            manifest = checkout / experiment.MANIFEST
            manifest.parent.mkdir(parents=True)
            manifest.write_bytes(b"closed")
            (checkout / "Cargo.lock").write_bytes(b"fixed")
            envelope = {"production_manifest_sha256": hashlib.sha256(b"closed").hexdigest(),
                        "snapshot_files": {"Cargo.lock": hashlib.sha256(b"fixed").hexdigest()}}
            with patch.object(experiment, "review_inputs", return_value=(envelope, {}, b"opened")), \
                    patch("builtins.print"):
                experiment.prepare(checkout)
                self.assertEqual(manifest.read_bytes(), b"opened")
                with self.assertRaisesRegex(AssertionError, "closed production"):
                    experiment.prepare(checkout)
                (checkout / "Cargo.lock").write_bytes(b"changed")
                with self.assertRaisesRegex(AssertionError, "fixed input"):
                    experiment.prepare(checkout)

    @unittest.skipUnless(os.name == "posix", "requires Unix links")
    def test_install_checks_exercise_real_staging_mutations_before_public_success(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "runtime"
            source = Path(directory) / "source"
            source.mkdir(mode=0o700)
            (source / "LICENSE-MIT").write_bytes(b"reviewed")
            dest, offered = root / "harn", root / "candidates/harn"
            posts = []

            def reply(_url, route, *_args, **_kwargs):
                if route == experiment.INSTALL:
                    return {"supported": True}
                if route == experiment.INSTALLED:
                    return {"harn": dest.exists()}
                if route == experiment.DEFAULTS:
                    return {"harn": {"command": str(dest / "harn"), "args": []}}
                self.assertEqual(route, experiment.INSTALL + "?report=true")
                license_path = offered / "LICENSE-MIT"
                if dest.exists():
                    posts.append("repeat")
                    return {"success": True}
                if not offered.exists():
                    message = "Missing Harn Linux prebuilt cache"
                elif license_path.is_symlink():
                    message = "missing or redirected"
                elif license_path.stat().st_nlink != 1:
                    message = "file metadata"
                elif license_path.read_bytes() != b"reviewed":
                    message = "checksum mismatch"
                else:
                    offered.rename(dest)
                    posts.append("cold")
                    return {"success": True}
                posts.append(message)
                return {"success": False, "message": message}

            evidence = {}
            with patch.object(experiment, "get", side_effect=reply), \
                    patch.object(experiment, "verify_bundle") as verify:
                experiment.install_checks("http://127.0.0.1/v1", root, source, {"directory": "harn"}, evidence)
                verify.assert_called_once_with(dest, {"directory": "harn"})
            self.assertEqual(posts, ["Missing Harn Linux prebuilt cache", "checksum mismatch",
                                     "missing or redirected", "file metadata", "cold", "repeat"])
            self.assertEqual(evidence["verified_members"], 7)
            self.assertEqual((source / "LICENSE-MIT").read_bytes(), b"reviewed")

    def test_bound_read_requires_original_tool_id_and_continuation_confirmation(self):
        def request(probe, *messages):
            return {"model": experiment.harn.MODEL, "stream": True,
                    "tools": [{"function": {"name": "read_file"}}],
                    "messages": [{"role": "user", "content": probe.prompt}, *messages]}

        first = experiment.Chat(read_value="private fixture value")
        first.release.set()
        delta, finish = first.response(request(first))
        self.assertEqual((delta["tool_calls"][0]["id"], finish), (experiment.READ_CALL, "tool_calls"))
        same_id = {"role": "tool", "tool_call_id": experiment.READ_CALL, "content": first.read_value}
        self.assertEqual(first.response(request(first, same_id)), ({"content": first.reply}, "stop"))
        wrong = experiment.Chat(read_value=first.read_value)
        wrong.release.set()
        wrong.response(request(wrong))
        with self.assertRaisesRegex(AssertionError, "original read result ID"):
            wrong.response(request(wrong, dict(same_id, tool_call_id="another-id")))

        second = experiment.Chat(previous=first.reply)
        second.release.set()
        history = {"role": "user", "content": f"<conversation_history>\n[assistant]\n{first.reply}\n</conversation_history>"}
        self.assertEqual(second.response(request(second, history))[1], "stop")
        self.assertEqual(second.response(request(second, {"role": "user", "content": "restate it briefly"}))[1],
                         "stop")

        forged = experiment.Chat(previous=first.reply)
        with self.assertRaisesRegex(AssertionError, "persisted assistant reply"):
            forged.response(request(forged, {"role": "assistant", "content": first.reply}))
        client_history = experiment.body("session", Path("/fixture"), forged)["messages"][0]
        with self.assertRaisesRegex(AssertionError, "forwarded client history"):
            forged.response(request(forged, history, client_history))
        with self.assertRaisesRegex(AssertionError, "historical tool frame"):
            forged.response(request(forged, history, same_id))

    def test_revocation_requires_error_without_success(self):
        experiment.require_denial(lambda: 'data: {"type":"chat.error"}\n\n')
        for stream in ('', 'data: {"type":"chat.done"}\n'):
            with self.subTest(stream=stream), self.assertRaises(AssertionError):
                experiment.require_denial(lambda: stream)

    def test_configure_selects_on_an_empty_draft(self):
        capabilities = [{"source": "session_model", "status": "supported"},
                        {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"}]
        selection = {"source": "session_model", "model": experiment.MODEL_ID}
        server = type("Server", (), {"server_port": 12000, "key": "synthetic"})()
        responses = [{}, {"connection": {"connection_id": "fixture"}}, {},
                     {"model_source_capabilities": capabilities}, {"id": "draft"}, {},
                     {"selected_model": selection}]
        for limit in (experiment.LOW_FIXTURE_OUTPUT_LIMIT, experiment.harn.MODEL_OUTPUT_LIMIT):
            with self.subTest(limit=limit), patch.object(experiment, "get", side_effect=responses) as get:
                self.assertEqual(experiment.configure("url", Path("/fixture"), "?directory=x", server, limit),
                                 ("fixture", "draft"))
                provider = get.call_args_list[0].args[2]["providers"][experiment.PROVIDER]
                self.assertEqual(provider["models"][experiment.harn.MODEL]["limit"]["output"], limit)
                self.assertEqual(get.call_args_list[4].args, ("url", "/session?directory=x", {}))
                self.assertEqual(get.call_args_list[5].kwargs["method"], "PUT")

    def test_first_turn_only_stops_at_readback(self):
        @contextmanager
        def first_turn(_url, _query, _data, _server, probe, _observe):
            self.assertIsNotNone(probe.read_value)
            probe.requests = 2
            pending = Future()
            pending.set_result("\n".join("data: " + json.dumps(row) for row in (
                {"type": "chat.delta", "delta": probe.reply}, {"type": "chat.done"},
            )))
            yield "request", pending

        summary = {"agent_binding": {"acp_agent": "harn"}, "full_access": False}
        evidence = {}
        with tempfile.TemporaryDirectory() as directory, \
                patch.object(experiment, "configure", return_value=("connection", "session")) as configure, \
                patch.object(experiment, "active_turn", side_effect=first_turn) as active, \
                patch.object(experiment, "get", return_value=summary) as get:
            experiment.model_checks("url", "?directory=x", Path(directory), object(), None,
                                    evidence, first_turn_only=True, output_limit=experiment.LOW_FIXTURE_OUTPUT_LIMIT)
        active.assert_called_once()
        self.assertEqual(configure.call_args.args[-1], experiment.LOW_FIXTURE_OUTPUT_LIMIT)
        get.assert_called_once_with("url", "/session/session/ui/summary?directory=x")
        self.assertEqual(evidence, {"completed_turns": 1, "stage": "first_turn",
                                    "read_call_correlated": True, "authenticated_completed_turn_requests": 2})


if __name__ == "__main__":
    unittest.main()
