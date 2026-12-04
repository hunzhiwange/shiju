"""Exercise the independent siGit fixture without a gateway or Cargo."""
from contextlib import redirect_stdout
from http.client import HTTPConnection
from io import StringIO
import json
from pathlib import Path
import socket
import sys
import tempfile
import unittest
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_sigit_linux_unix_mcp as probe


class UnixConnection(HTTPConnection):
    def __init__(self, path):
        super().__init__("127.0.0.1", 1, timeout=2)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(2)
        self.sock.connect(str(self.path))


class SigitUnixMcpTests(unittest.TestCase):
    def test_empty_selection_starts_with_a_new_draft_and_explicit_model_binding(self):
        query = "?directory=/fixture"
        model = {"source": "session_model", "model": probe.MODEL_ID}
        with patch.object(probe, "get", side_effect=[
            {"id": "mounted", "projectID": "fixture"}, {"selected_model": model},
            {"id": "unmounted", "projectID": "fixture"}, {"selected_model": model},
        ]) as get:
            self.assertEqual(probe.select_draft_model("http://gateway", query, "fixture"), "mounted")
            self.assertEqual(probe.select_draft_model("http://gateway", query, "fixture"), "unmounted")
            self.assertEqual(get.call_args_list, [
                call("http://gateway", "/session" + query, {}),
                call("http://gateway", "/session/mounted/acp-model-source" + query,
                     {"agent": "sigit", "selection": model}, method="PUT"),
                call("http://gateway", "/session" + query, {}),
                call("http://gateway", "/session/unmounted/acp-model-source" + query,
                     {"agent": "sigit", "selection": model}, method="PUT"),
            ])

    def test_arm64_experiment_requires_the_pinned_source_and_only_stamps_one_table(self):
        evidence = probe.sigit.ROOT / "docs/dev/acp/mcp-acceptance/linux"
        approval = probe.review_inputs(evidence / "sigit-arm64-v6-experiment.json",
                                       evidence / "sigit-arm64-v6-native-isolation.json",
                                       evidence / "sigit-arm64-v6-native-mcp.json")
        with tempfile.TemporaryDirectory() as name:
            archive = Path(name).resolve()
            manifest = archive / probe.MANIFEST
            manifest.parent.mkdir(parents=True)
            original = b'{"reviewed_runtimes": {}}\n'
            manifest.write_bytes(original)
            (archive / probe.SOURCE).write_text("{}")
            readonly = archive / probe.READ_ONLY_MANIFEST
            readonly.write_bytes(original)
            with self.assertRaisesRegex(AssertionError, "reviewed Unix MCP source pin"):
                probe.prepare(archive, approval)
            (archive / probe.SOURCE).write_bytes((probe.sigit.ROOT / probe.SOURCE).read_bytes())
            readonly.write_text('{"reviewed_runtimes": {"aarch64-unknown-linux-gnu": {}}}')
            with self.assertRaisesRegex(AssertionError, "empty read-only approval"):
                probe.prepare(archive, approval)
            self.assertEqual(manifest.read_bytes(), original)
            readonly.write_bytes(original)
            with redirect_stdout(StringIO()):
                probe.prepare(archive, approval)
            self.assertEqual(probe.read_json(manifest)["reviewed_runtimes"],
                             {"aarch64-unknown-linux-gnu": approval})
            self.assertEqual(readonly.read_bytes(), original)
            with self.assertRaisesRegex(AssertionError, "original empty Unix MCP manifest"):
                probe.prepare(archive, approval)

    def test_projected_call_uses_exact_one_time_identity_and_arguments(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "projection.sock"
            with probe.unix_server(path, probe.ProjectionHandler) as server:
                server.grant = probe.Grant()
                server.value = "fixture result"
                server.discoveries = 0

                def send(method, params, key=server.key):
                    with self.subTest(method=method):
                        http = UnixConnection(path)
                        try:
                            http.request("POST", probe.ROUTE, json.dumps({
                                "jsonrpc": "2.0", "id": 1, "method": method, "params": params,
                            }), {"Authorization": "Bearer " + key})
                            response = http.getresponse()
                            return response.status, response.read()
                        finally:
                            http.close()

                params = {"name": probe.TOOL, "arguments": probe.TOOL_ARGS,
                          "_meta": {"shijuCallId": "expected"}}
                self.assertEqual(send("tools/list", {}, "wrong-token")[0], 403)
                self.assertEqual(server.discoveries, 0)
                self.assertEqual(send("tools/list", {})[0], 200)
                self.assertEqual(send("tools/call", params)[0], 403)
                server.grant.issue("expected")
                self.assertEqual(send("tools/call", dict(params, _meta={"shijuCallId": "wrong"}))[0], 403)
                self.assertEqual(send("tools/call", dict(params, arguments={}))[0], 403)
                self.assertEqual(send("tools/call", params)[0], 200)
                self.assertEqual(send("tools/call", params)[0], 403)
                server.grant.issue("expected")
                server.grant.revoke()
                self.assertEqual(send("tools/call", params)[0], 403)
                self.assertEqual(server.grant.executions, 1)
            self.assertFalse(path.exists())

    def test_mounted_socket_is_matched_under_the_gateway_private_tmpdir(self):
        with tempfile.TemporaryDirectory(dir="/tmp") as folder:
            root = Path(folder)
            proc = root / "proc"
            mount = proc / "17/root/run/shiju/mcp.sock"
            mount.parent.mkdir(parents=True)
            private = root / "private"
            other = root / "other"
            wanted = private / "shiju-sigit-mcp-1/mcp.sock"
            unrelated = other / "shiju-sigit-mcp-2/mcp.sock"
            wanted.parent.mkdir(parents=True)
            unrelated.parent.mkdir(parents=True)
            with socket.socket(socket.AF_UNIX) as exact, socket.socket(socket.AF_UNIX) as different:
                exact.bind(str(wanted))
                different.bind(str(unrelated))
                mount.symlink_to(wanted)
                with patch.object(probe, "Path", side_effect=lambda name: proc if name == "/proc" else Path(name)):
                    self.assertEqual(probe.mounted_socket(17, "mcp.sock", "shiju-sigit-mcp-*",
                                                          parent=private), wanted)
                    with self.assertRaisesRegex(AssertionError, "host socket"):
                        probe.mounted_socket(17, "mcp.sock", "shiju-sigit-mcp-*", parent=other)

    def test_review_binds_distinct_native_receipts_to_the_same_engine(self):
        variant = probe.read_json(probe.sigit.ROOT / probe.SOURCE)["unix_mcp_candidate"]
        source = variant["prepared_tree_sha256"]
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            isolated, mounted, reviewed = (root / name for name in ("isolation.json", "mcp.json", "approval.json"))
            candidate = {
                "architecture": "aarch64", "revision": probe.MCP_REVISION,
                "source_tree_sha256": source, "formal_gateway": False, "candidate_only": True,
                "supervisor_sha256": "d" * 64,
            }
            native = dict(candidate, processes_reaped=True,
                          files={"package/sigit": {"sha256": "a" * 64, "executable": True}})
            mcp = dict(candidate, engine_sha256="a" * 64, executions=1, revoked_service_executions=0,
                       rejected_service_attempts=0, removed_socket_paths=2)
            probe.write_json(isolated, native)
            probe.write_json(mounted, mcp)
            approval = {"runtime": probe.runtime_contract(native), "prepared_tree_sha256": source,
                        "isolation_receipt_sha256": probe.sha256(isolated),
                        "unix_mcp_isolation_receipt_sha256": probe.sha256(mounted)}
            probe.write_json(reviewed, {"experimental_only": True, "reviewed_runtime": approval})
            self.assertEqual(probe.review_inputs(reviewed, isolated, mounted), approval)
            mcp["revision"] = probe.MCP_REVISION.replace("v6-unix-mcp", "v7")
            mounted.write_text(json.dumps(mcp))
            approval["unix_mcp_isolation_receipt_sha256"] = probe.sha256(mounted)
            reviewed.write_text(json.dumps({"experimental_only": True, "reviewed_runtime": approval}))
            with self.assertRaisesRegex(AssertionError, "independently reviewed receipts"):
                probe.review_inputs(reviewed, isolated, mounted)

    def test_model_fixture_checks_the_response_for_the_original_call(self):
        tool = probe.ToolTurn(outcome=True)
        tool.value = "expected tool result"
        payload = {
            "model": probe.MODEL, "stream": True,
            "tools": [{"function": {"name": probe.TOOL_NAME}}],
            "messages": [{"role": "user", "content": tool.marker}],
        }
        delta, finish = tool.response(payload)
        self.assertEqual(finish, "tool_calls")
        self.assertEqual(delta["tool_calls"][0]["id"], tool.call_id)
        payload["messages"].append({"role": "tool", "tool_call_id": "different", "content": tool.value})
        with self.assertRaisesRegex(AssertionError, "changed tool call identity"):
            tool.response(payload)
