import hashlib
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
        history = {"role": "assistant", "content": first.reply}
        self.assertEqual(second.response(request(second, history))[1], "stop")
        self.assertEqual(second.response(request(second, {"role": "user", "content": "restate it briefly"}))[1],
                         "stop")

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
        with patch.object(experiment, "get", side_effect=responses) as get:
            self.assertEqual(experiment.configure("url", Path("/fixture"), "?directory=x", server),
                             ("fixture", "draft"))
        self.assertEqual(get.call_args_list[4].args, ("url", "/session?directory=x", {}))
        self.assertEqual(get.call_args_list[5].kwargs["method"], "PUT")


if __name__ == "__main__":
    unittest.main()
