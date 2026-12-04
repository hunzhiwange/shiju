"""Exercise the independent siGit fixture without a gateway or Cargo."""
from http.client import HTTPConnection
import json
from pathlib import Path
import socket
import sys
import tempfile
import unittest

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
