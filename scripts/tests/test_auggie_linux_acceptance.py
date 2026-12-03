"""Cover Auggie's artifact and candidate patch boundaries without launching the CLI."""

from base64 import b64encode
from concurrent.futures import Future
import hashlib
import importlib.util
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError
from urllib.request import Request, ProxyHandler, build_opener

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import auggie, auggie_linux_acceptance as acceptance

module_spec = importlib.util.spec_from_file_location("auggie_linux_patch", auggie.PATCH_DIR / "apply-linux.py")
linux_patch = importlib.util.module_from_spec(module_spec)
module_spec.loader.exec_module(linux_patch)


class GatewayAcceptanceTests(unittest.TestCase):
    def test_revoked_mcp_requires_a_real_rejection_without_a_model_request(self):
        context = Mock(workspace=Path("/private/workspace"))
        server = Mock()
        context.rejection.side_effect = lambda phase, result: self.assertIs(result, True)
        for status in (400, 403, 409):
            context.request.side_effect = acceptance.GatewayError(status, "/chat/stream", "fixture")
            acceptance.reject_revoked_mcp(context, "?directory=fixture", "session", server)
            self.assertEqual(server.probe.requests, 0)
        context.request.side_effect = None
        context.request.return_value = 'data: {"type":"chat.error","error":"review revoked"}\n\n'
        acceptance.reject_revoked_mcp(context, "?directory=fixture", "session", server)
        for stream in ['data: {"type":"chat.done"}\n\n',
                       'data: {"type":"chat.error"}\n\ndata: {"type":"chat.done"}\n\n']:
            context.request.return_value = stream
            with self.assertRaises(AssertionError):
                acceptance.reject_revoked_mcp(context, "?directory=fixture", "session", server)
        def forwarded(*args):
            server.probe.requests += 1
            return 'data: {"type":"chat.error"}\n\n'
        context.request.side_effect = forwarded
        with self.assertRaises(AssertionError):
            acceptance.reject_revoked_mcp(context, "?directory=fixture", "session", server)

    def test_gateway_chat_requests_restricted_session_model_reads(self):
        context = Mock()
        context.workspace = Path("/private/workspace")
        request = acceptance.body(context, "session", "fixture prompt")
        self.assertEqual(request["acp_model_source"], "session_model")
        self.assertEqual(request["options"], {"cwd": "/private/workspace", "full_access": False,
                                               "acp_permission_mode": "approve-reads"})
        self.assertEqual(request["model"], acceptance.MODEL_ID)

    def test_failed_turn_cancels_only_its_original_stream_and_releases_the_waiter(self):
        context, pending = Mock(), Future()
        def stopped(*args, **options):
            pending.set_result("cancelled")
            return json.dumps({"cancelled": True})
        context.request.side_effect = stopped
        acceptance.stop_failed_turn(context, "launch", "?directory=/owned", "original-stream", pending)
        context.request.assert_called_once_with("launch", "/chat/stream/original-stream/stop?directory=/owned",
                                                {}, method="POST", timeout=5)
        context.close_gateway.assert_not_called()

    def test_failed_turn_closes_its_gateway_if_stop_fails_or_does_not_release_the_stream(self):
        for failure in (True, False):
            context, pending = Mock(), Future()
            context.request.side_effect = RuntimeError("stop unavailable") if failure else None
            context.request.return_value = json.dumps({"cancelled": True})
            with patch.object(acceptance, "wait", return_value=Mock(done=set())):
                acceptance.stop_failed_turn(context, "launch", "", "original-stream", pending)
            context.close_gateway.assert_called_once_with()
            pending.cancel()

    def test_completed_failed_turn_needs_no_further_cancellation(self):
        context, pending = Mock(), Future()
        pending.set_result("already closed")
        acceptance.stop_failed_turn(context, "launch", "", "original-stream", pending)
        context.request.assert_not_called()
        context.close_gateway.assert_not_called()

    def test_loopback_catalog_advertises_only_the_authenticated_served_model(self):
        http = build_opener(ProxyHandler({}))
        with acceptance.model_server(acceptance.LinuxModelHandler, "fixture-catalog-key") as server:
            url = f"http://127.0.0.1:{server.server_port}"
            headers = {"Authorization": "Bearer fixture-catalog-key"}
            with http.open(Request(url + "/v1/models", headers=headers), timeout=5) as response:
                catalog = json.loads(response.read())
            self.assertEqual(catalog, {"object": "list", "data": [
                {"id": auggie.MODEL, "object": "model"}]})
            for request in [Request(url + "/v1/models"), Request(url + "/other", headers=headers)]:
                with self.assertRaises(HTTPError) as error:
                    http.open(request, timeout=5)
                self.assertEqual(error.exception.code, 403)

    def test_model_selection_reserves_an_unnamed_session_before_the_first_turn(self):
        context = Mock()
        context.request.side_effect = [json.dumps({"id": "reserved"}), json.dumps({
            "selected_model": {"source": "session_model", "model": acceptance.MODEL_ID}})]
        session = acceptance.select_session(context, "session_model", "?directory=/workspace")
        self.assertEqual(session["id"], "reserved")
        self.assertEqual(context.request.call_args_list[0].args,
                         ("session_model", "/session?directory=/workspace", {}))
        self.assertEqual(context.request.call_args_list[1].args[1],
                         "/session/reserved/acp-model-source?directory=/workspace")
        self.assertEqual(context.request.call_args_list[1].kwargs["method"], "PUT")
        self.assertNotIn("timeout", context.request.call_args_list[0].kwargs)
        self.assertEqual(context.request.call_args_list[1].kwargs["timeout"], 180)

    def test_installation_runs_twice_then_binds_the_pinned_native_payload(self):
        with tempfile.TemporaryDirectory() as directory:
            context = Mock()
            context.architecture = "x86_64"
            context.env = {"VIBEWINDOW_CONFIG_DIR": directory}
            runtime = Path(directory) / "acp-runtime/auggie-0.37.1-linux-x64-unix-v1"
            target = {"files": {"node": {"sha256": "a" * 64, "executable": True}},
                      "node": {"entry_sha256": "a" * 64}}

            def response(phase, route, body=None, **options):
                if route == acceptance.INSTALL_ROUTE:
                    return json.dumps({"supported": True})
                if route.startswith(acceptance.INSTALL_ROUTE + "?"):
                    self.assertEqual(options["method"], "POST")
                    self.assertEqual(options["timeout"], 600)
                    return json.dumps({"success": True})
                if route.endswith("/defaults"):
                    return json.dumps({"auggie": {"command": str(runtime / "auggie"), "args": ["--acp"]}})
                return json.dumps({"auggie": True})

            context.request.side_effect = response
            with patch.object(acceptance, "sha256", return_value="a" * 64), \
                    patch.object(acceptance, "verify_elf") as elf:
                found, pin = acceptance.install_runtime(context, {"targets": {"x64": target}})
            self.assertEqual((found, pin), (runtime, target))
            self.assertEqual(sum(call.args[1] == acceptance.INSTALL_ROUTE + "?report=true"
                                 for call in context.request.call_args_list), 2)
            context.discover_candidate.assert_called_once_with(runtime / "auggie", runtime / "node", arguments=("--acp",))
            context.record_artifact_files.assert_called_once_with(runtime, target["files"])
            elf.assert_called_once_with(runtime / "node", "x86_64")

    def test_chat_probe_requires_native_tool_stream_and_prior_history(self):
        probe = acceptance.ChatProbe(("previous reply",))
        probe.release.set()
        body = {"model": auggie.MODEL, "stream": True, "tools": [{"function": {"name": "view"}}],
                "messages": [{"role": "user", "content": probe.prompt},
                             {"role": "assistant", "content": "previous reply"}]}
        self.assertEqual(probe.response(body), ({"content": probe.reply}, "stop"))
        for value in [dict(body, stream=False), dict(body, tools=[]),
                      dict(body, messages=body["messages"][:1])]:
            with self.subTest(value=value), self.assertRaises(AssertionError):
                probe.response(value)

    def test_mounted_probe_uses_namespace_paths_and_rejects_wrong_result_id(self):
        fixtures = {kind: {"name": kind + "-fixture", "path": Path("/host/private") / kind,
                           "body": kind + "-body-secret", "attachment": kind + "-attachment-secret"}
                    for kind in ("native", "selected", "unselected")}
        probe = acceptance.MountedProbe(fixtures, Mock(), False)
        catalogue = '\n'.join(json.dumps({"name": kind + "-fixture", "location": path}) for kind, path in [
            ("native", "/tmp/work/.augment/skills/native-fixture/SKILL.md"),
            ("selected", "/run/shiju/skills/selected-fixture/SKILL.md")])
        body = {"model": auggie.MODEL, "stream": True, "tools": [{"function": {"name": "view"}}],
                "messages": [{"role": "user", "content": probe.prompt},
                             {"role": "system", "content": catalogue}]}
        result, finish = probe.response(body)
        self.assertEqual(finish, "tool_calls")
        arguments = json.loads(result["tool_calls"][0]["function"]["arguments"])
        self.assertEqual(arguments["path"], "/tmp/work/.augment/skills/native-fixture/SKILL.md")
        self.assertNotIn("/host/private", json.dumps(result))
        body["messages"].append({"role": "tool", "tool_call_id": "other", "content": "native-body-secret"})
        with self.assertRaisesRegex(AssertionError, "original tool result ID"):
            probe.response(body)

    def test_missing_mcp_catalogue_cannot_advance_or_fabricate_a_completed_read(self):
        fixtures = {"selected": {"attachment": "selected-attachment"}}
        service = Mock(read_nonce="read-nonce", counter_nonce="counter-nonce")
        probe = acceptance.MountedProbe(fixtures, service, False)
        probe.step = 3
        pending = {"id": "original-read", "step": "selected_read"}
        probe.pending = pending
        body = {"model": auggie.MODEL, "stream": True,
                "tools": [{"function": {"name": "view"}}],
                "messages": [{"role": "user", "content": probe.prompt},
                             {"role": "tool", "tool_call_id": "original-read",
                              "content": "selected-attachment"}]}
        for _ in range(3):
            with self.assertRaisesRegex(AssertionError, "did not advertise"):
                probe.response(body)
            self.assertEqual(probe.step, 3)
            self.assertIs(probe.pending, pending)
            self.assertEqual(probe.ids, {})
        body["tools"].append({"function": {"name": "read_probe_coexistence"}})
        result, finish = probe.response(body)
        self.assertEqual(finish, "tool_calls")
        self.assertEqual(probe.step, 4)
        self.assertEqual(result["tool_calls"][0]["function"]["name"], "read_probe_coexistence")
        self.assertEqual(set(probe.ids), {"read_probe"})

    def test_a_finished_fixture_without_gateway_done_cannot_count_as_completion(self):
        context = Mock()
        acceptance.complete(context, "continuation", 'data: {"type":"chat.delta","delta":"reply"}\n', "reply")
        context.effect.assert_called_once_with("continuation", False)
        context.reset_mock()
        stream = ('data: {"type":"chat.delta","delta":"reply"}\n'
                  'data: {"type":"chat.done"}\n'
                  'data: {"type":"chat.error","error":"failed"}\n')
        acceptance.complete(context, "continuation", stream, "reply")
        context.effect.assert_called_once_with("continuation", False)


class StagingTests(unittest.TestCase):
    def archive(self, *, symlink=False):
        entry = b"native Auggie fixture"
        manifest = {"name": "@augmentcode/auggie", "version": "0.37.1"}
        archive_bytes = BytesIO()
        with tarfile.open(fileobj=archive_bytes, mode="w:gz") as archive:
            for name, contents in (("package.json", json.dumps(manifest).encode()), ("augment.mjs", entry)):
                member = tarfile.TarInfo("package/" + name)
                if symlink and name == "augment.mjs":
                    member.type = tarfile.SYMTYPE
                    member.linkname = "/outside"
                    archive.addfile(member)
                else:
                    member.size = len(contents)
                    archive.addfile(member, BytesIO(contents))
        payload = archive_bytes.getvalue()
        contract = {"package": manifest["name"], "version": manifest["version"], "bin": "augment.mjs",
                    "integrity": "sha512-" + b64encode(hashlib.sha512(payload).digest()).decode("ascii"),
                    "original": {"augment.mjs": hashlib.sha256(entry).hexdigest()}}
        return payload, contract, entry

    def test_stages_only_the_verified_native_package(self):
        payload, contract, content = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            entry = acceptance.stage_native(payload, package, contract)
            self.assertEqual(entry.read_bytes(), content)
            self.assertEqual({file.name for file in package.iterdir()}, {"package.json", "augment.mjs"})

    def test_rejects_a_modified_archive_before_staging(self):
        payload, contract, _ = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            with self.assertRaisesRegex(ValueError, "integrity mismatch"):
                acceptance.stage_native(payload + b"modified", package, contract)
            self.assertFalse(package.exists())

    def test_repeated_staging_reuses_only_the_complete_verified_package(self):
        payload, contract, _ = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            first = acceptance.stage_native(payload, package, contract)
            identity = first.stat().st_ino
            self.assertEqual(acceptance.stage_native(payload, package, contract), first)
            self.assertEqual(first.stat().st_ino, identity)
            extra = package / "unexpected.mjs"
            extra.write_bytes(b"unexpected")
            with self.assertRaisesRegex(ValueError, "differs from verified archive"):
                acceptance.stage_native(payload, package, contract)
            extra.unlink()
            first.write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError, "differs from verified archive"):
                acceptance.stage_native(payload, package, contract)
            self.assertEqual(first.read_bytes(), b"modified")

    def test_interrupted_staging_leaves_no_package_and_can_retry(self):
        payload, contract, content = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            write = Path.write_bytes

            def interrupted_write(path, data):
                if path.name == contract["bin"]:
                    raise OSError("disk full")
                return write(path, data)

            with patch.object(Path, "write_bytes", interrupted_write):
                with self.assertRaisesRegex(OSError, "disk full"):
                    acceptance.stage_native(payload, package, contract)
            self.assertFalse(package.exists())
            self.assertEqual(list(Path(directory).iterdir()), [])
            self.assertEqual(acceptance.stage_native(payload, package, contract).read_bytes(), content)

    def test_rejects_redirected_or_incomplete_cache_without_repair(self):
        payload, contract, _ = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            package = root / "package"
            package.symlink_to(root / "missing", target_is_directory=True)
            with self.assertRaisesRegex(ValueError, "differs from verified archive"):
                acceptance.stage_native(payload, package, contract)
            self.assertTrue(package.is_symlink())
            package.unlink()
            entry = acceptance.stage_native(payload, package, contract)
            entry.unlink()
            with self.assertRaisesRegex(ValueError, "differs from verified archive"):
                acceptance.stage_native(payload, package, contract)
            self.assertFalse(entry.exists())

    def test_rejects_redirected_file_and_missing_execute_permission(self):
        payload, contract, _ = self.archive()
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            entry = acceptance.stage_native(payload, package, contract)
            entry.chmod(0o600)
            with self.assertRaisesRegex(ValueError, "differs from verified archive"):
                acceptance.stage_native(payload, package, contract)
            entry.chmod(0o700)
            outside = package.parent / "outside"
            entry.rename(outside)
            entry.symlink_to(outside)
            with self.assertRaisesRegex(ValueError, "differs from verified archive"):
                acceptance.stage_native(payload, package, contract)

    def test_rejects_a_link_even_with_a_matching_archive_digest(self):
        payload, contract, _ = self.archive(symlink=True)
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / "package"
            with self.assertRaisesRegex(ValueError, "archive layout"):
                acceptance.stage_native(payload, package, contract)
            self.assertFalse(package.exists())

    def test_gateway_install_failure_does_not_discover_or_record_a_candidate(self):
        with tempfile.TemporaryDirectory() as directory:
            context = Mock()
            context.architecture = "x86_64"
            context.env = {"VIBEWINDOW_CONFIG_DIR": directory}
            context.request.side_effect = [json.dumps({"supported": True}), json.dumps({"success": False})]
            target = {"files": {"node": {"sha256": "a" * 64, "executable": True}}}
            context.check.side_effect = lambda phase, condition: self.assertIs(condition, True)
            with self.assertRaises(AssertionError):
                acceptance.install_runtime(context, {"targets": {"x64": target}})
            context.discover_candidate.assert_not_called()
            context.record_artifact_files.assert_not_called()

    def test_gateway_requires_formal_install_support_before_posting(self):
        with tempfile.TemporaryDirectory() as directory:
            context = Mock()
            context.architecture = "x86_64"
            context.env = {"VIBEWINDOW_CONFIG_DIR": directory}
            context.request.return_value = json.dumps({"supported": False})
            context.check.side_effect = lambda phase, condition: self.assertIs(condition, True)
            with self.assertRaises(AssertionError):
                acceptance.install_runtime(context, {"targets": {"x64": {"files": {"node": {}}}}})
            self.assertEqual(context.request.call_count, 1)
            context.discover_candidate.assert_not_called()

    def test_installed_discovery_wait_covers_the_bounded_server_tree_verification(self):
        with tempfile.TemporaryDirectory() as directory:
            context = Mock(architecture="x86_64", env={"VIBEWINDOW_CONFIG_DIR": directory})
            runtime = Path(directory) / "acp-runtime/auggie-0.37.1-linux-x64-unix-v1"
            context.request.side_effect = [json.dumps({"supported": True}),
                json.dumps({"success": True}),
                json.dumps({"auggie": {"command": str(runtime / "auggie"), "args": ["--acp"]}}),
                RuntimeError("installed boundary")]
            context.check.side_effect = lambda phase, condition: self.assertIs(condition, True)
            with self.assertRaisesRegex(RuntimeError, "installed boundary"):
                acceptance.install_runtime(context, {"targets": {"x64": {"files": {"node": {}}}}})
            calls = context.request.call_args_list
            self.assertNotIn("timeout", calls[0].kwargs)
            self.assertEqual(calls[1].kwargs["timeout"], 600)
            self.assertNotIn("timeout", calls[2].kwargs)
            self.assertEqual(calls[3].args[1], "/global/config/acp/installed")
            self.assertEqual(calls[3].kwargs["timeout"], 180)
            context.discover_candidate.assert_not_called()


class NodeRuntimeTests(unittest.TestCase):
    def test_requires_a_successful_stable_node_20_or_newer_version(self):
        env = {"PATH": "/fixture/bin"}
        for version, status, expected in [
            (b"v20.0.0\n", 0, True), (b"v22.12.0\n", 0, True),
            (b"v18.20.0\n", 0, False), (b"v20.0.0-rc.1\n", 0, False),
            (b"v22.0.0\n", 1, False), (b"unexpected", 0, False),
        ]:
            with self.subTest(version=version, status=status), \
                    patch.object(acceptance.shutil, "which", return_value="/fixture/bin/node"), \
                    patch.object(acceptance.subprocess, "run", return_value=
                                 subprocess.CompletedProcess([], status, version, b"")) as run:
                self.assertEqual(acceptance.supported_node(env), expected)
                self.assertEqual(run.call_args.args[0], ["/fixture/bin/node", "--version"])
                self.assertEqual(run.call_args.kwargs["env"], env)

    def test_missing_or_unusable_runtime_is_an_explicit_gap(self):
        with patch.object(acceptance.shutil, "which", return_value=None), \
                patch.object(acceptance.subprocess, "run") as run:
            self.assertFalse(acceptance.supported_node({"PATH": ""}))
            run.assert_not_called()
        for error in [OSError("unavailable"), subprocess.TimeoutExpired("node", 10)]:
            with self.subTest(error=type(error).__name__), \
                    patch.object(acceptance.shutil, "which", return_value="/fixture/bin/node"), \
                    patch.object(acceptance.subprocess, "run", side_effect=error):
                self.assertFalse(acceptance.supported_node({"PATH": "/fixture/bin"}))


class PatchTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.package = Path(directory.name).resolve()
        self.entry = self.package / "augment.mjs"
        self.bridge = self.package / "session-model.mjs"
        self.anchor = linux_patch.CALL.encode("ascii")
        self.original = (b"#!/usr/bin/env node\r\n" + linux_patch.BRIDGE_IMPORT + self.anchor
                         + linux_patch.MCP_TRANSPORT.encode("ascii")
                         + linux_patch.MCP_SETTINGS_ACCESS.encode("ascii")
                         + linux_patch.MCP_CONFIG.encode("ascii") + b"\r\n")
        self.entry.write_bytes(self.original)
        self.bridge_source = b"model bridge\n" + linux_patch.FETCH.encode("ascii")
        self.bridge.write_bytes(self.bridge_source)

    def hashes(self):
        return {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                for path in (self.entry, self.bridge)}

    def test_restricted_patch_preserves_surrounding_bytes(self):
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            linux_patch.apply(self.package)
        patched = self.entry.read_bytes()
        self.assertTrue(patched.startswith(b"#!/usr/bin/env node\r\n"))
        self.assertTrue(patched.endswith(b"\r\n"))
        self.assertIn(linux_patch.UNIX_MCP_TRANSPORT.encode("ascii"), patched)
        self.assertIn(linux_patch.UNIX_MCP_CONFIG.encode("ascii"), patched)
        self.assertIn(linux_patch.UNIX_MCP_SETTINGS_ACCESS.encode("ascii"), patched)
        self.assertIn(b'process.platform==="linux"&&process.env.SHIJU_AUGGIE_RESTRICTED==="1"', patched)
        self.assertIn(b'"shijuCallId":n', patched)
        self.assertNotIn(b'"shiju.auggie.toolCallId"', patched)
        self.assertIn(linux_patch.UNIX_FETCH.encode("ascii"), self.bridge.read_bytes())
        self.assertNotIn(linux_patch.FETCH.encode("ascii"), self.bridge.read_bytes())
        self.assertEqual((self.package / "linux-http.mjs").read_bytes(),
                         (auggie.PATCH_DIR / "linux-http.mjs").read_bytes())
        self.assertEqual((self.package / "linux-launch.mjs").read_bytes(),
                         (auggie.PATCH_DIR / "linux-launch.mjs").read_bytes())
        self.assertEqual((self.package / "linux-mcp.mjs").read_bytes(),
                         (auggie.PATCH_DIR / "linux-mcp.mjs").read_bytes())

    def test_wrong_bridge_does_not_change_entry(self):
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            self.bridge.write_bytes(b"modified bridge")
            with self.assertRaisesRegex(RuntimeError, "reviewed v2 files"):
                linux_patch.apply(self.package)
        self.assertEqual(self.entry.read_bytes(), self.original)

    def test_ambiguous_anchor_does_not_change_entry(self):
        duplicate = self.original + self.anchor
        self.entry.write_bytes(duplicate)
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            with self.assertRaisesRegex(RuntimeError, "anchor mismatch"):
                linux_patch.apply(self.package)
        self.assertEqual(self.entry.read_bytes(), duplicate)

    def test_missing_or_ambiguous_transport_anchor_does_not_publish_patch(self):
        for source in [b"no fetch", self.bridge_source * 2]:
            with self.subTest(source=source):
                self.bridge.write_bytes(source)
                with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
                    with self.assertRaisesRegex(RuntimeError, "transport anchor mismatch"):
                        linux_patch.apply(self.package)
                self.assertEqual(self.entry.read_bytes(), self.original)
                self.assertEqual(self.bridge.read_bytes(), source)
                self.assertFalse((self.package / "linux-http.mjs").exists())

    def test_missing_native_mcp_transport_or_config_anchor_does_not_publish_patch(self):
        for anchor in [linux_patch.MCP_TRANSPORT.encode("ascii"),
                       linux_patch.MCP_CONFIG.encode("ascii"),
                       linux_patch.MCP_SETTINGS_ACCESS.encode("ascii"), linux_patch.BRIDGE_IMPORT]:
            with self.subTest(anchor=anchor):
                source = self.original.replace(anchor, b"missing")
                self.entry.write_bytes(source)
                with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
                    with self.assertRaisesRegex(RuntimeError, "transport/config anchor mismatch"):
                        linux_patch.apply(self.package)
                self.assertEqual(self.entry.read_bytes(), source)
                self.assertEqual(self.bridge.read_bytes(), self.bridge_source)
                self.assertFalse((self.package / "linux-http.mjs").exists())

    def test_redirected_transport_destination_does_not_modify_external_file(self):
        outside = self.package / "outside.mjs"
        outside.write_bytes(b"outside")
        for name in ["linux-http.mjs", "linux-launch.mjs", "linux-mcp.mjs"]:
            with self.subTest(name=name):
                destination = self.package / name
                destination.symlink_to(outside)
                with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
                    with self.assertRaisesRegex(RuntimeError, "destination already exists"):
                        linux_patch.apply(self.package)
                self.assertEqual(outside.read_bytes(), b"outside")
                self.assertEqual(self.entry.read_bytes(), self.original)
                self.assertEqual(self.bridge.read_bytes(), self.bridge_source)
                destination.unlink()

    def test_native_discovery_requires_the_original_entry(self):
        self.entry.chmod(0o700)
        metadata = {"name": "@augmentcode/auggie", "version": "0.37.1"}
        (self.package / "package.json").write_text(json.dumps(metadata))
        launcher = self.package / "auggie"
        launcher.symlink_to(self.entry)
        contract = {"package": metadata["name"], "version": metadata["version"], "bin": self.entry.name,
                    "original": {self.entry.name: self.hashes()[self.entry.name]}, "files": self.hashes()}
        self.assertEqual(auggie.verify_package_entry(launcher, self.package, contract, original=True)[0],
                         self.entry)
        with patch.object(linux_patch, "V2_DIGESTS", self.hashes()):
            linux_patch.apply(self.package)
        with self.assertRaisesRegex(AssertionError, "digest mismatch"):
            auggie.verify_package_entry(launcher, self.package, contract, original=True)
