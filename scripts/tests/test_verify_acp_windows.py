"""Unit and native process fixture coverage for the Windows ACP verifier."""
import argparse
from contextlib import closing, redirect_stdout
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import io
import json
import os
from pathlib import Path
import sqlite3
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from urllib.request import ProxyHandler, Request, build_opener

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_windows as verifier


STREAM = 'data: {"type":"chat.delta","delta":"finished"}\n\ndata: {"type":"chat.done"}\n\n'
MODEL = "http://127.0.0.1:34567/v1/chat/completions"
ROLES = ("native", "native_read", "selected", "selected_read", "mcp")


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = {"stage": "probe", "first_failure": None, "turns": {}, "adapters": []}
        self.ctx = verifier.Context(agent="claude", model="loopback", architecture="x64", root=root,
                                    workspace=root, env={}, credential_ref=None, report=self.report)

    def turn(self, phase, *, calls=None, stream=STREAM):
        turn = verifier.Turn(self.ctx, phase)
        turn.session, turn.source, turn.stream = "private-session", "session_model", stream
        turn.chat_active = True
        names = ROLES if phase in ("mounted", "rejected") else ROLES[:2]
        result = []
        for role in names:
            call_id = calls[role] if calls is not None else f"{phase}-{role}"
            turn.model_request(MODEL, results=result, calls={role: call_id})
            result.append({"tool_use_id": call_id, "is_error": role == "mcp" and phase == "rejected",
                           "content": {"native_read": turn.marker, "mcp": turn.mcp_marker}.get(role)})
        turn.model_request(MODEL, results=result)
        turn.chat_active = False
        if phase in ("mounted", "rejected"):
            turn.decisions = ["once" if phase == "mounted" else "reject"]
        return turn

    def test_mounted_and_negative_rounds(self):
        audit = self.ctx.root / "audit"
        for phase in verifier.PHASES:
            with self.subTest(phase=phase):
                audit.write_bytes(b"sse\r\n" if phase in ("mounted", "removed", "rejected") else b"")
                offset = 5 if phase in ("removed", "rejected") else 0
                turn = self.turn(phase)
                receipt = turn.evidence(audit, offset)
                self.assertEqual(receipt["mcp_calls"], int(phase == "mounted"))
                serialized = json.dumps(receipt)
                self.assertNotIn(turn.session, serialized)
                self.assertNotIn(turn.marker, serialized)
                self.assertNotIn(f"{phase}-native", serialized)

    def test_zero_rounds_does_not_pass(self):
        with self.assertRaisesRegex(verifier.Failure, "incomplete_turns"):
            self.ctx.finish()

    def test_initialize_and_empty_sse_do_not_count_as_a_model_turn(self):
        turn = verifier.Turn(self.ctx, "baseline")
        turn.stream = 'data: {"type":"chat.done"}\n\n'
        with self.assertRaisesRegex(verifier.Failure, "missing_model_answer"):
            turn.evidence(self.ctx.root / "audit", 0)

    def test_gateway_error_is_not_hidden_by_terminal_success(self):
        with self.assertRaisesRegex(verifier.Failure, "gateway_turn_failed"):
            verifier.stream_counts(STREAM + 'data: {"type":"chat.error","error":"secret"}\n\n')

    def test_rejects_call_id_from_earlier_round(self):
        baseline = self.turn("baseline")
        with self.assertRaisesRegex(verifier.Failure, "reused_tool_call_id"):
            self.turn("mounted", calls=dict.fromkeys(ROLES, baseline.calls["native"][0]))

    def test_fresh_id_needs_a_correlated_current_result(self):
        turn = verifier.Turn(self.ctx, "baseline")
        turn.chat_active = True
        turn.model_request(MODEL, calls={"native_read": "current-id"})
        turn.model_request(MODEL, results=[{"tool_use_id": "old-id", "content": turn.marker}])
        turn.session, turn.source, turn.stream = "session", "session_model", STREAM
        with self.assertRaisesRegex(verifier.Failure, "missing_tool_result"):
            turn.evidence(self.ctx.root / "audit", 0)

    def test_model_result_must_contain_this_turns_random_file_content(self):
        turn = verifier.Turn(self.ctx, "baseline")
        turn.chat_active = True
        turn.model_request(MODEL, calls={"native_read": "new-id"})
        with self.assertRaisesRegex(verifier.Failure, "invalid_model_evidence"):
            turn.model_request(MODEL, results=[{"tool_use_id": "new-id", "content": "prior content"}])

    def test_rejected_round_cannot_reach_mcp_tools_call(self):
        audit = self.ctx.root / "audit"
        audit.write_bytes(b"sse\r\nsse\r\n")
        with self.assertRaisesRegex(verifier.Failure, "unexpected_mcp_audit"):
            self.turn("rejected").evidence(audit, 5)

    def test_mounted_turn_requires_selected_transport(self):
        audit = self.ctx.root / "audit"
        self.ctx.mcp_transport = "stdio"
        audit.write_text("sse\n", encoding="ascii")
        with self.assertRaisesRegex(verifier.Failure, "unexpected_mcp_audit"):
            self.turn("mounted").evidence(audit, 0)
        audit.write_text("stdio\n", encoding="ascii")
        self.assertEqual(self.turn("mounted").evidence(audit, 0)["mcp_calls"], 1)

    def test_http_bridge_fixture_audits_only_the_authorized_read(self):
        with self.ctx.coexistence(transport="http") as config:
            self.ctx._mcp_attachment.write_text("private marker", encoding="ascii")
            request = Request(config["url"], json.dumps({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "read_probe", "arguments": {}},
            }).encode(), {header["name"]: header["value"] for header in config["headers"]})
            with build_opener(ProxyHandler({})).open(request, timeout=5) as response:
                self.assertEqual(json.load(response)["result"]["content"][0]["text"], "private marker")
        self.assertEqual(self.report["mcp_transport"], "http")

    def test_stdio_fixture_returns_a_read_from_the_reviewed_absolute_command(self):
        with patch.object(verifier, "pe_architecture", return_value="x64"), patch.object(
            verifier, "host_architecture", return_value="x64"
        ), self.ctx.coexistence(transport="stdio") as config:
            self.ctx._mcp_attachment.write_text("private marker", encoding="ascii")
            self.assertTrue(Path(config["command"]).is_absolute())
            self.assertEqual(config["env"], [])
            child = subprocess.run(
                [config["command"], *config["args"]], text=True, capture_output=True, check=True,
                input=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                  "params": {"name": "read_probe", "arguments": {}}}) + "\n",
                timeout=5,
            )
            self.assertEqual(json.loads(child.stdout)["result"]["content"][0]["text"], "private marker")
        self.assertEqual(self.report["mcp_transport"], "stdio")

    def test_employee_diagnostics_without_authenticated_turns_remain_incomplete(self):
        self.ctx.agent = "employee-acp"
        self.ctx.employee_diagnostics_observed()
        with self.assertRaisesRegex(verifier.Failure, "employee_authenticated_turn_evidence_required"):
            self.ctx.finish()

    def test_employee_evidence_uses_its_own_lifecycle_and_identity(self):
        self.ctx.agent = "employee-acp"
        self.ctx.employee_diagnostics_observed()
        stream = STREAM.replace('"chat.done"', '"chat.done","session_id":"private-gateway-session"')
        for phase in ("authenticated", "reconnected", "stopped"):
            observed = (stream.replace('"chat.done"', '"chat.done","finish_reason":"cancelled"')
                        if phase == "stopped" else stream)
            self.ctx.employee_turn(phase, observed,
                                   gateway_session="private-gateway-session", acp_session="private-acp-session")
        with self.assertRaisesRegex(verifier.Failure, "adapter_identity_missing"):
            self.ctx.finish()
        self.report["adapters"].append({"architecture": "x64", "version": "1.2.3", "sha256": "a" * 64})
        self.ctx.finish()
        self.assertEqual(self.report["turns"], {})
        self.assertNotIn("private-", json.dumps(self.report["employee"]))

    def test_employee_reconnect_rejects_a_replaced_backend_session(self):
        self.ctx.agent = "employee-acp"
        self.ctx.employee_diagnostics_observed()
        stream = STREAM.replace('"chat.done"', '"chat.done","session_id":"gateway"')
        self.ctx.employee_turn("authenticated", stream, gateway_session="gateway", acp_session="original")
        with self.assertRaisesRegex(verifier.Failure, "employee_session_changed"):
            self.ctx.employee_turn("reconnected", stream, gateway_session="gateway", acp_session="other")

    def test_caught_failure_remains_first_failure(self):
        with self.assertRaisesRegex(verifier.Failure, "probe_caught_failure"):
            with self.ctx.coexistence():
                try:
                    with self.ctx.turn("baseline"):
                        raise RuntimeError("private-payload")
                except RuntimeError:
                    pass
                self.report["stage"] = "later"
                verifier.record_failure(self.report, verifier.Failure("later_failure"))
                self.ctx.finish()
        self.assertEqual(self.report["first_failure"],
                         {"stage": "baseline", "category": "operation_failed"})
        self.assertNotIn("private-payload", json.dumps(self.report))

    def test_model_mode_cannot_be_relabelled(self):
        turn = verifier.Turn(self.ctx, "baseline")
        turn.chat_active = True
        self.ctx.model = "real"
        with self.assertRaisesRegex(verifier.Failure, "model_boundary_mismatch"):
            turn.model_request(MODEL)


class InputTests(unittest.TestCase):
    def test_canonical_keys_match_42_item_baseline(self):
        expected = """
            aionrs amp-acp auggie autohand claude codebuddy codex copilot corust-agent
            cortex-code cursor deepagents dimcode dirac droid employee-acp gemini glm-acp-agent
            goose grok harn hermes iflow junie kilocode kimi kiro mimo-code nova omp opencode
            openclaw pi poolside qoder qwen sigit snow stakpak trae vibe vtcode
        """.split()
        output = io.StringIO()
        with redirect_stdout(output):
            self.assertEqual(verifier.main(["--list-agents"]), 0)
        self.assertEqual(output.getvalue().splitlines(), sorted(expected))

    def test_two_keys_load_only_their_own_file(self):
        with tempfile.TemporaryDirectory() as directory:
            probes = Path(directory).resolve()
            for key in ("claude", "glm-acp-agent"):
                path = probes / (key.replace("-", "_") + ".py")
                path.write_text(f"AGENT = {key!r}\ndef run(context):\n    return AGENT\n",
                                encoding="utf-8")
            with patch.object(verifier, "PROBES", probes):
                claude, claude_digest = verifier.load_probe("claude")
                glm, glm_digest = verifier.load_probe("glm-acp-agent")
                self.assertEqual((claude(None), glm(None)), ("claude", "glm-acp-agent"))
                self.assertNotEqual(claude_digest, glm_digest)
                with self.assertRaisesRegex(verifier.Failure, "unknown_agent"):
                    verifier.load_probe("../claude")
                with self.assertRaisesRegex(verifier.Failure, "probe_missing"):
                    verifier.load_probe("codex")

    def test_pe_recognizes_wrong_machine_before_starting_it(self):
        with tempfile.TemporaryDirectory() as directory:
            exe = Path(directory) / "sample.exe"
            dos = bytearray(64)
            dos[:2] = b"MZ"
            struct.pack_into("<I", dos, 60, len(dos))
            for machine, expected in ((0x8664, "x64"), (0xAA64, "arm64"), (0x014C, None)):
                pe = b"PE\0\0" + struct.pack("<H14xHHH", machine, 112, 2, 0x20B)
                exe.write_bytes(dos + pe + bytes(110))
                self.assertEqual(verifier.pe_architecture(exe), expected)
            exe.write_bytes(b"MZ")
            with self.assertRaisesRegex(verifier.Failure, "invalid_pe"):
                verifier.pe_architecture(exe)

    def test_seed_gateway_uses_auth_and_does_not_store_cleartext_token(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            token = "unique-fixture-token"
            verifier.seed_gateway(root, root, token)
            for config in (".shiju-harness-dev", ".shiju-harness"):
                db = root / config / "database/vibe-window.sqlite3"
                with closing(sqlite3.connect(db)) as connection:
                    stored, = connection.execute("SELECT skey_hash FROM gateway_skeys").fetchone()
                    self.assertEqual(len(stored), 64)
                self.assertNotIn(token.encode(), db.read_bytes())

    def test_gateway_artifact_machine_mismatch_is_nonzero(self):
        with tempfile.TemporaryDirectory() as directory:
            artifact = Path(directory) / "shiju.exe"
            artifact.touch()
            args = argparse.Namespace(agent="claude", model="loopback", gateway=str(artifact))
            with patch.object(verifier, "host_architecture", return_value="x64"), \
                 patch.object(verifier.sys, "getwindowsversion", create=True,
                              return_value=argparse.Namespace(build=26100)), \
                 patch.object(verifier, "pe_architecture", return_value="arm64"), \
                 patch.object(verifier, "native_process") as launch:
                report = verifier.accept(args)
                self.assertNotEqual(report["exit_code"], 0)
                self.assertEqual(report["first_failure"]["category"], "gateway_architecture_mismatch")
                launch.assert_not_called()


class GatewayFixture(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def respond(self, code, body=b"{}", content_type="application/json"):
        self.send_response(code)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/v1/global/health":
            self.respond(200)
        elif self.headers.get("Authorization") != "Bearer " + os.environ["ACP_FIXTURE_TOKEN"]:
            self.respond(401)
        elif self.path == "/v1/global/config":
            self.respond(200, json.dumps({"cwd": str(Path.cwd())}).encode())
        elif self.path == "/v1/mcp":
            config = json.loads(os.environ["ACP_FIXTURE_MCP"])
            url = config["url"]
            headers = {item["name"]: item["value"] for item in config["headers"]}
            opener = build_opener(ProxyHandler({}))
            with opener.open(Request(url, headers=headers), timeout=5) as sse:
                self.assert_endpoint(sse.readline())
                route = sse.readline().decode().strip().removeprefix("data: ")
                request = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                           "params": {"name": "read_probe", "arguments": {}}}
                call = Request(url.removesuffix("/sse") + route, json.dumps(request).encode(), headers)
                with opener.open(call, timeout=5) as response:
                    if response.status != 202:
                        raise RuntimeError("unexpected MCP response")
                for line in sse:
                    if line.startswith(b"data: "):
                        answer = json.loads(line[6:])["result"]["content"][0]["text"]
                        break
            self.respond(200, answer.encode())
        elif self.path == "/v1/chat/stream":
            self.respond(200, STREAM.encode(), "text/event-stream")
        elif self.path == "/v1/fixture-adapter":
            child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"],
                                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL)
            self.respond(200, json.dumps({"pid": child.pid}).encode())
        else:
            self.respond(404)

    @staticmethod
    def assert_endpoint(line):
        if line != b"event: endpoint\n":
            raise RuntimeError("missing MCP SSE endpoint")


def gateway_fixture():
    with ThreadingHTTPServer(("127.0.0.1", 0), GatewayFixture) as server:
        print(f"VibeWindow Gateway listening on http://127.0.0.1:{server.server_port}", flush=True)
        server.serve_forever()


@unittest.skipUnless(os.name == "nt", "requires native Windows process and DACL APIs")
class NativeFixtureTests(unittest.TestCase):
    def test_two_owned_job_processes_use_distinct_private_roots_and_ports(self):
        from contextlib import ExitStack

        with tempfile.TemporaryDirectory() as base, ExitStack() as stack:
            urls, roots, exits = [], [], []
            architecture = verifier.host_architecture()
            for agent in ("claude", "glm-acp-agent"):
                root = verifier.create_private_root(Path(base).resolve())
                roots.append(root)
                attachment, audit = root / "attachment.txt", root / "audit.log"
                attachment.write_text(agent, encoding="ascii")
                config = stack.enter_context(verifier.readonly_mcp(attachment, audit))
                env = verifier.private_environment(root)
                env.update(ACP_FIXTURE_TOKEN=agent, ACP_FIXTURE_MCP=json.dumps(config))
                log = root / "gateway.log"
                receipt = {}
                exits.append(receipt)
                command = [sys.executable, str(Path(__file__).resolve()), "--fixture-gateway"]
                child, job = stack.enter_context(verifier.native_process(command, root, env, log, receipt))
                self.assertEqual(verifier.native_architecture(child.handle), architecture)
                url = verifier.wait_gateway(child, log, agent)
                urls.append(url)
                self.assertEqual(json.loads(verifier.http_body(url, "/global/config", agent))["cwd"],
                                 str(root))
                self.assertEqual(verifier.http_body(url, "/mcp", agent), agent)
                self.assertEqual(audit.read_text(encoding="ascii").splitlines(), ["sse"])
                result = verifier.http_body(url, "/chat/stream", agent, sse=True)
                self.assertEqual(verifier.stream_counts(result), {"done": 1, "errors": 0})
                adapter = json.loads(verifier.http_body(url, "/fixture-adapter", agent))
                report = {"adapters": []}
                context = verifier.Context(agent=agent, model="loopback", architecture=architecture,
                                           root=root, workspace=root, env=env,
                                           credential_ref=None, report=report)
                context.job, context.gateway_pid = job, child.pid
                context.adapter_identity(adapter["pid"], "3.11.0")
                self.assertEqual(report["adapters"][0]["architecture"], architecture)
            self.assertEqual(len(set(urls)), 2)
            self.assertEqual(len(set(roots)), 2)
            stack.close()
            for receipt in exits:
                self.assertTrue(receipt["job_terminated"])
                self.assertEqual(receipt["remaining_processes"], 0)
                self.assertIsInstance(receipt["process_exit_code"], int)


if __name__ == "__main__":
    if sys.argv[1:] == ["--fixture-gateway"]:
        gateway_fixture()
    else:
        unittest.main()
