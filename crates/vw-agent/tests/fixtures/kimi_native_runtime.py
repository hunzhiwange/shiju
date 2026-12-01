#!/usr/bin/env python3
"""Loopback KAP and stdio ACP substitute for the real gateway integration test."""
import json
import os
from pathlib import Path
import sys
import traceback
from http.server import BaseHTTPRequestHandler, HTTPServer

profile = Path(os.environ["KIMI_CODE_HOME"])
assert profile.parent == Path(os.environ["HOME"])
assert profile.name == "profile" and profile.parent.parent.name == "kimi-runtime"
assert not os.environ.get("SHIJU_KIMI_NATIVE_TEST_ROOT")
marker = profile / "fake-official-authorization"
subject = Path(__file__).with_name("subject")


class Kap(BaseHTTPRequestHandler):
    def reply(self, data):
        assert self.headers["Authorization"] == "Bearer fixture-kap-process-token-only"
        payload = json.dumps({"code": 0, "data": data}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert body["provider"] == "managed:kimi-code"
        if self.path == "/api/v1/oauth/login":
            assert body["region"] == "global"
            assert not marker.exists()
            self.reply({
                "status": "pending",
                "flow_id": "fixture-local-flow",
                "verification_uri": "https://auth.kimi.ai/activate",
                "user_code": "CODE-123",
                "interval": 1,
                "expires_in": 60,
            })
        elif self.path == "/api/v1/oauth/logout":
            marker.unlink(missing_ok=True)
            self.reply({})
        else:
            raise AssertionError(self.path)

    def do_GET(self):
        if self.path == "/api/v1/oauth/login":
            marker.write_text(subject.read_text())
            reply = {"status": "authenticated", "flow_id": "fixture-local-flow"}
        elif self.path == "/api/v1/oauth/userinfo":
            reply = (
                {"kind": "ok", "userInfo": {"userId": marker.read_text(), "unpublished": "private-profile-field"}}
                if marker.exists()
                else {"kind": "error"}
            )
        elif self.path == "/api/v1/oauth/region":
            reply = {"region": "global"}
        elif self.path == "/api/v1/models":
            assert marker.exists()
            reply = {"items": [
                {
                    "provider": "managed:kimi-code",
                    "model": "fixture-model",
                    "display_name": "Fixture model",
                    "max_context_size": 32000,
                },
                {"provider": "external", "model": "foreign-model"},
            ]}
        elif self.path == "/api/v1/oauth/usage":
            assert marker.exists()
            reply = {"kind": "ok", "quota": {
                "usages": {"limit5h": {"usedRatio": 0.25, "resetAt": "2026-12-02T14:00:00Z"}},
                "extraUsage": {"balanceCents": 120},
            }}
        else:
            raise AssertionError(self.path)
        self.reply(reply)


def emit(message):
    print(json.dumps({"jsonrpc": "2.0", **message}), flush=True)


def acp():
    assert marker.exists()
    config = (profile / "config.toml").read_text()
    assert 'enabled = ["*"]' in config and "require_trust = true" in config
    for line in sys.stdin:
        request = json.loads(line)
        if "id" not in request:
            continue
        method = request["method"]
        params = request.get("params", {})
        if method == "initialize":
            result = {"protocolVersion": 1, "agentCapabilities": {"loadSession": True}}
        elif method == "session/new":
            assert Path(params["cwd"]).name == "project"
            result = {"sessionId": "native-fixture-session"}
        elif method in ("session/load", "session/resume", "session/close"):
            assert params["sessionId"] == "native-fixture-session"
            result = {}
        elif method in ("session/set_model", "session/set_config_option"):
            assert params.get("modelId", params.get("value")) == "fixture-model"
            result = {"configOptions": []}
        elif method == "session/prompt":
            assert params["sessionId"] == "native-fixture-session"
            assert params["prompt"] == [{"type": "text", "text": "hello"}]
            emit({"method": "session/update", "params": {
                "sessionId": params["sessionId"],
                "update": {"sessionUpdate": "agent_message_chunk", "content": {
                    "type": "text", "text": "official fixture reply",
                }},
            }})
            result = {"stopReason": "end_turn"}
        else:
            raise AssertionError(method)
        emit({"id": request["id"], "result": result})


if sys.argv[1] == "web":
    assert sys.argv[2:] == ["--json", "--host", "127.0.0.1", "--port", "0"]
    server = HTTPServer(("127.0.0.1", 0), Kap)
    print(json.dumps({
        "origin": f"http://127.0.0.1:{server.server_port}",
        "token": "fixture-kap-process-token-only",
        "kimi_agent_protocol_version": "1.0.0",
    }), flush=True)
    server.serve_forever()
else:
    assert sys.argv[1:] == ["acp"]
    try:
        acp()
    except Exception:
        Path(__file__).with_name("acp-error").write_text(traceback.format_exc())
        raise
