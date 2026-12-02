#!/usr/bin/env python3
"""Verify macOS OMP's native model configuration through a private gateway."""

import argparse
import hashlib
import json
from pathlib import Path
import platform
import secrets
import subprocess
import tempfile
from urllib.parse import urlencode

from acp_skill_coexistence.omp import Handler
from verify_acp_approval import environment, gateway, request, require
from verify_acp_integration import ROOT
from verify_acp_skill_coexistence import model_server


MODEL = "omp-private-cli-local"
PROFILE = "acp-omp"
FIXTURE = ROOT / "crates/vw-agent/tests/fixtures/acp-model-connections/macos/omp.json"


class Turn:
    def __init__(self, history):
        self.prompt = "OMP native probe " + secrets.token_hex(16)
        self.reply = "OMP_NATIVE_" + secrets.token_hex(16)
        self.history = history
        self.requests = 0
        self.failure = None

    def response(self, body):
        require(body["model"] == MODEL and body["stream"] is True,
                "wrong OMP native model or streaming contract")
        users = json.dumps([message["content"] for message in body["messages"]
                            if message["role"] == "user"])
        require(all(prompt in users for prompt in [*self.history, self.prompt]),
                "OMP native session history is incomplete")
        self.requests += 1
        return {"content": self.reply}, "stop"


def chat(url, query, session, server, history):
    probe = server.probe = Turn(history)
    stream = request(url, "/chat/stream" + query, {
        "session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
        "options": {"full_access": True},
        "messages": [{"role": "user", "content": probe.prompt}],
    })
    events = [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]
    text = "".join(event["delta"] for event in events if event["type"] == "chat.delta")
    require(probe.reply in text and sum(event["type"] == "chat.done" for event in events) == 1
            and all(event["type"] != "chat.error" for event in events),
            "OMP native gateway prompt did not complete")
    require(probe.requests == 1 and probe.failure is None, "incorrect OMP native request count")
    options = json.loads(request(url, f"/session/{session}/acp-options" + query))
    require(options["selected_model"] == {"source": "cli_local"}, "wrong native model source")
    return probe.prompt


def run(binary, entry):
    arch = {"arm64": "aarch64", "x86_64": "x86_64"}.get(platform.machine())
    require(platform.system() == "Darwin" and arch is not None, "native macOS host required")
    host = f"{arch}-apple-darwin"
    runtime = json.loads(FIXTURE.read_text())["hosts"][host]["runtime"]
    sha256 = hashlib.sha256()
    with entry.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            sha256.update(block)
    digest = sha256.hexdigest()
    require(digest == runtime["sha256"], "OMP binary mismatch for the native host")

    with tempfile.TemporaryDirectory(prefix="omp-cli-local-") as temporary:
        root = Path(temporary).resolve()
        env = environment(root)
        env["PATH"] = "/usr/bin:/bin"
        models = root / "models.json"
        models.write_text("{}")
        env["VIBEWINDOW_DISABLE_MODELS_FETCH"] = "1"
        env["VIBEWINDOW_MODELS_PATH"] = str(models)
        workspace = root / "workspace"
        workspace.mkdir(mode=0o700)
        agent = Path(env["HOME"]) / ".omp/agent"
        agent.mkdir(mode=0o700, parents=True)
        env["PI_CODING_AGENT_DIR"] = str(agent)
        version = subprocess.run([entry, "--version"], env=env, cwd=workspace,
                                 capture_output=True, timeout=15)
        require(version.returncode == 0 and version.stdout.strip() == f"omp/{runtime['version']}".encode(),
                "unexpected OMP executable version")

        with model_server(Handler, secrets.token_hex(24)) as server:
            native_models = agent / "models.yml"
            native_models.write_text(json.dumps({"providers": {"omp-fixture": {
                "api": "openai-completions", "apiKey": server.key,
                "baseUrl": f"http://127.0.0.1:{server.server_port}/v1",
                "models": [{"id": MODEL, "name": "OMP native fixture",
                            "contextWindow": 32768, "maxTokens": 1024}],
            }}}))
            native_models.chmod(0o600)
            (agent / "config.yml").write_text(json.dumps({"modelRoles": {
                "default": f"omp-fixture/{MODEL}",
            }}))
            query = "?" + urlencode({"directory": str(workspace)})
            with gateway(binary, root, env, cwd=workspace, verify_cleanup=True) as url:
                request(url, "/global/config", {
                    "workspace_dir": str(workspace),
                    "acp": {"omp": {"command": str(entry),
                                    "args": ["acp", "--offline", "--no-extensions", "--no-lsp"]}},
                    "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "omp"}}},
                }, method="PATCH")
                session = json.loads(request(url, "/session" + query, {"title": "OMP native probe"}))["id"]
                require(json.loads(request(url, f"/session/{session}/full-access" + query,
                                           True, method="PUT")) is True,
                        "isolated session did not grant native tool access")
                first = chat(url, query, session, server, [])

            with gateway(binary, root, env, cwd=workspace, reuse_database=True, verify_cleanup=True) as url:
                chat(url, query, session, server, [first])

    print(json.dumps({"host": host, "version": runtime["version"], "sha256": digest,
                      "source": "cli_local", "protocol": "chat", "authenticated": True,
                      "requests": 2, "reopened": True}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gateway-bin", type=Path, required=True)
    parser.add_argument("--omp-bin", type=Path, required=True)
    args = parser.parse_args()
    run(args.gateway_bin.resolve(strict=True), args.omp_bin.resolve(strict=True))
