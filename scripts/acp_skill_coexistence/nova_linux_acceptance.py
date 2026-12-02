"""Check Nova's official CLI-local route and probe the isolated Linux candidate."""

import argparse
from base64 import b64encode
import hashlib
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.parse import urlencode

from verify_acp_approval import GatewayError, environment
from verify_acp_integration import ROOT, platform_process, require, text_updates
from verify_acp_linux_backend import PHASES, host_architecture, sha256, verify_elf
from verify_acp_skill_coexistence import make_skill, model_server

from . import nova

MANAGED = ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
PATCHES = ROOT / "patches/acp-model-source"
ASSETS = PATCHES / "nova"
CONTRACT_PATH = MANAGED / "contracts.json"
INSTALL_ROUTE = "/desktop/acp-install/nova"
ORIGINAL_CLI = "ee9d26976cda1beda9b86a0f05aea0e04a77665ae89d8cfbe5395a11ca6e9935"
OWNER_APPROVAL = "compass.owner-approval.v1"
PROJECTION = "shiju_coexistence"


def contract():
    return json.loads(CONTRACT_PATH.read_text())["nova"]


def package_identity(package, pin):
    metadata = json.loads((package / "package.json").read_text())
    require((metadata["name"], metadata["version"]) == (pin["package"], pin["version"]),
            "Nova installed package identity differs from the pin")


def run(context):
    reports = {phase: {"status": "blocked", "reason": "capability_unverified"} for phase in PHASES}
    for phase in ("cli_local", "continuation", "cancellation", "recovery"):
        reports[phase]["reason"] = "credential_unavailable"
    reports["session_model"]["reason"] = "source_unverified"
    capabilities = json.loads(context.request("session_model", "/acp-model-source/nova"))
    sources = capabilities["model_source_capabilities"]
    context.check("cli_local", {"source": "cli_local", "status": "supported"} in sources)
    context.rejection("session_model", {
        "source": "session_model", "status": "unsupported", "reason": "unsupported_cli",
    } in sources)

    query = "?" + urlencode({"directory": str(context.workspace)})
    session = json.loads(context.request("session_model", "/session" + query, {"title": "Nova Linux"}))
    route = f"/session/{session['id']}/acp-model-source" + query
    try:
        context.request("session_model", route,
                        {"agent": "nova", "selection": {"source": "session_model"}}, method="PUT")
    except GatewayError as error:
        context.rejection("session_model", error.status == 400 and
                          "no verified entry point" in str(error))
    else:
        context.rejection("session_model", False)
    options = json.loads(context.request(
        "cli_local", route, {"agent": "nova", "selection": {"source": "cli_local"}}, method="PUT",
    ))
    context.check("cli_local", options["selected_model"] == {"source": "cli_local"})

    phase = "installation"
    instructions = json.loads(context.request(phase, INSTALL_ROUTE))
    context.check(phase, instructions["supported"] is True
                  and any("@compass-ai/nova@1.1.65" in command for command in instructions["commands"]))
    if not all(shutil.which(tool, path=context.env["PATH"]) for tool in ("npm", "node")):
        reports[phase]["reason"] = "runtime_unavailable"
    else:
        prefix = context.home / ".local"
        context.env.update(NPM_CONFIG_PREFIX=str(prefix), NPM_CONFIG_IGNORE_SCRIPTS="true",
                           NPM_CONFIG_REGISTRY="https://registry.npmjs.org/",
                           NPM_CONFIG_FETCH_RETRIES="0", NPM_CONFIG_FETCH_TIMEOUT="20000",
                           PATH=str(prefix / "bin") + ":" + context.env["PATH"])
        context.start_gateway()
        pin = contract()
        package = prefix / "lib/node_modules" / pin["package"]
        wrapper = package / pin["bin"]
        for _ in range(2):
            receipt = json.loads(context.request(phase, INSTALL_ROUTE + "?report=true", method="POST"))
            if not receipt.get("success"):
                break
            package_identity(package, pin)
            context.effect(phase, sha256(wrapper) == pin["files"][pin["bin"]]
                           and sha256(package / "dist/cli.js") == ORIGINAL_CLI)
        if receipt.get("success"):
            reports[phase] = {"status": "passed"}
            spec = json.loads(context.request("launch", "/global/config/acp/defaults"))["nova"]
            context.effect("launch", spec["args"] == ["acp"]
                           and Path(spec["command"]).resolve(strict=True) == wrapper.resolve(strict=True))
        else:
            reports[phase]["reason"] = "artifact_unavailable"

    context.check("cleanup", json.loads(context.request("cleanup", "/permission" + query)) == [])
    context.close_gateway()
    context.effect("cleanup", not context.cleanup_failed)
    reports["cleanup"] = {"status": "passed"}
    return reports


def stage_candidate(archive, root, architecture):
    pin = contract()
    overlay = json.loads((ASSETS / "linux.json").read_text())
    require(f"{architecture}-unknown-linux-gnu" in overlay["targets"], "unlisted Nova target")
    require(archive.stat().st_size <= 32 * 1024 * 1024, "unexpected Nova archive size")
    integrity = "sha512-" + b64encode(hashlib.sha512(archive.read_bytes()).digest()).decode("ascii")
    require(integrity == pin["integrity"], "Nova archive integrity mismatch")
    package = root / overlay["revision"]
    package.mkdir(mode=0o700)
    with tarfile.open(archive, "r:gz") as source:
        for member in source:
            if member.isdir():
                continue
            name = Path(member.name)
            require(member.isfile() and name.parts[:1] == ("package",) and len(name.parts) > 1
                    and ".." not in name.parts, "unexpected Nova archive entry")
            destination = package.joinpath(*name.parts[1:])
            destination.parent.mkdir(parents=True, exist_ok=True)
            with source.extractfile(member) as stream, destination.open("xb") as output:
                shutil.copyfileobj(stream, output)
    package_identity(package, pin)
    for filename in ("apply.py", "apply_linux.py"):
        subprocess.run([sys.executable, "-I", str(ASSETS / filename), str(package)],
                       cwd=root, check=True, capture_output=True, timeout=30)
    files = {**pin["files"], **overlay["files"]}
    # Linux invokes the request-owned HTTP projection. The Darwin stdio helpers
    # are never installed by this diagnostic.
    files = {name: digest for name, digest in files.items() if not name.endswith(".py")}
    for name, digest in files.items():
        require(sha256(package / name) == digest, "Nova candidate digest mismatch")
    return package / pin["bin"], {"archive_integrity": integrity, "revision": overlay["revision"],
                                  "files": files, "version": pin["version"]}


class CandidateHandler(nova.Handler):
    def do_POST(self):
        if self.path != "/shiju-vtcode-mcp/" + PROJECTION:
            return super().do_POST()

        # A diagnostic MCP fixture, bound to this probe's distinct credential.
        if self.headers.get("Authorization") != "Bearer " + self.server.projection_token:
            self.send_error(403)
            return
        size = int(self.headers["Content-Length"])
        require(0 < size < 65536, "invalid projection fixture request size")
        rpc = json.loads(self.rfile.read(size))
        if rpc["method"] == "tools/list":
            result = {"tools": [{"name": "read_probe", "description": "Read a fixture",
                                 "inputSchema": {"type": "object", "properties": {}}}]}
        else:
            require(rpc["method"] == "tools/call", "unexpected projection fixture method")
            params = rpc["params"]
            require(params["name"] == "read_probe" and params["arguments"] == {}
                    and params["_meta"]["shiju.nova.toolCallId"] == self.server.approved,
                    "unapproved Nova projection invocation")
            self.server.executions += 1
            self.server.approved = None
            result = {"content": [{"type": "text", "text": self.server.probe.fixtures["mcp"]}]}
        data = json.dumps({"jsonrpc": "2.0", "id": rpc["id"], "result": result}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


class CandidateProbe(nova.Probe):
    def response(self, body):
        if body.get("tools"):
            require(body.get("stream") is True, "Nova candidate did not use streaming Messages")
        return super().response(body)


class ContinuationProbe:
    def __init__(self, history, fixtures, mounted):
        self.history = history
        self.fixtures = fixtures
        self.mounted = mounted
        self.requests = 0
        self.failure = None

    def response(self, body):
        tools = {tool["name"] for tool in body.get("tools", [])}
        if not tools:
            return {"content": "Nova fixture session"}
        require(body["model"] == nova.MODEL and body.get("stream") is True,
                "unexpected Nova continuation model or protocol")
        require(any(message["role"] == "user" and self.history in json.dumps(message["content"])
                    for message in body["messages"]), "Nova lost the previous turn")
        require((nova.MCP_TOOL in tools) == self.mounted, "Nova retained the wrong MCP directory")
        catalog = json.dumps([body.get("system"), body["tools"]])
        for kind, skill in self.fixtures["skills"].items():
            require((skill["name"] in catalog) == (kind in ("native", "project")
                    or (kind == "selected" and self.mounted)), "Nova retained the wrong skill directory")
        self.requests += 1
        return {"content": "NOVA_CONTINUED"}


def initialize(peer):
    hello, _ = peer.call("initialize", {"protocolVersion": 1,
        "clientCapabilities": {"_meta": {OWNER_APPROVAL: True}}})
    require(hello["protocolVersion"] == 1 and hello["_meta"]["ownerApprovalRequired"] is True
            and hello["agentCapabilities"]["_meta"][OWNER_APPROVAL] is True,
            "Nova handshake did not enforce owner approval")


def prompt(peer, session, message, expected, on_frame=None):
    result, frames = peer.call("session/prompt", {"sessionId": session,
        "prompt": [{"type": "text", "text": message}]}, on_frame)
    outcome = result.get("_meta", {}).get("compass", {}).get("turnOutcome", {})
    require(result["stopReason"] == "end_turn" and outcome.get("status") not in ("failed", "queued")
            and expected in "".join(text_updates(frames)), "Nova did not finish the fixture turn")


def continuation(peer, model, session, history, fixtures, mounted):
    model.probe = probe = ContinuationProbe(history, fixtures, mounted)
    executions = model.executions
    prompt(peer, session, "Continue from the previous reply.", "NOVA_CONTINUED")
    require(probe.failure is None and probe.requests == 1 and model.executions == executions,
            "unexpected Nova continuation or tool execution")
    return probe.requests


def candidate_turn(command, cwd, env, model, server_definition, fixtures, phase):
    mounted = phase in ("mounted", "rejected")
    rejected = phase == "rejected"
    model.probe = probe = CandidateProbe(fixtures, mounted, rejected)
    marker = fixtures["skills"]["selected"]
    metadata = {OWNER_APPROVAL: True}
    if mounted:
        metadata["shiju.skillMounts"] = {"version": 1, "skills": [{
            "name": marker["name"], "path": str(marker["path"]),
        }]}
    model.approved, model.executions = None, 0
    decisions = []
    history = "Read the available fixture resources. " + secrets.token_hex(8)
    with platform_process(command, cwd, env, cwd.parent / "nova.log") as peer:
        initialize(peer)
        session, _ = peer.call("session/new", {"cwd": str(cwd), "_meta": metadata,
                                               "mcpServers": [server_definition] if mounted else []})
        require(session["_meta"]["ownerApprovalRequired"] is True, "Nova session lacks owner approval")

        def on_frame(frame):
            if frame.get("method") not in ("permission/request", "session/request_permission"):
                return
            data = frame["params"]
            call = data["toolCall"]
            require(data["sessionId"] == session["sessionId"], "foreign Nova approval")
            call_id = call["toolCallId"]
            mcp = probe.approves({"title": call["title"], "arguments": call.get("rawInput")})
            if mcp:
                require(call_id == probe.mcp_pending and not decisions, "unexpected Nova MCP approval")
                kind = "reject_once" if rejected else "allow_once"
                decisions.append(kind)
                if not rejected:
                    model.approved = call_id
            else:
                # The fixture may only authorize its own read-only native calls.
                require(call_id in probe.calls.values()
                        and probe.mcp_pending != call_id, "unexpected Nova native approval")
                kind = "allow_once"
            option = next(item["optionId"] for item in data["options"] if item["kind"] == kind)
            reply = {"jsonrpc": "2.0", "id": frame["id"], "result": {
                "outcome": {"outcome": "selected", "optionId": option},
            }}
            peer.child.stdin.write(json.dumps(reply) + "\n")
            peer.child.stdin.flush()

        prompt(peer, session["sessionId"], history, "COEXISTENCE_DONE", on_frame)
        continuation_requests = continuation(peer, model, session["sessionId"], history, fixtures, mounted)
    expected = {"native", "native_read", "project", "project_read"}
    if mounted:
        expected.update(("selected", "selected_read", "mcp"))
    require(probe.failure is None and probe.completed.keys() == expected and probe.requests > len(expected),
            "Nova did not return its correlated native tool results")
    require(decisions == (["reject_once" if rejected else "allow_once"] if mounted else [])
            and model.executions == int(mounted and not rejected), "unexpected Nova MCP execution count")
    return {"phase": phase, "model_requests": probe.requests, "tool_results": len(expected),
            "approvals": decisions, "mcp_executions": model.executions,
            "continuation_requests": continuation_requests}, session["sessionId"], history


def recover_without_mounts(command, cwd, env, model, session, history, fixtures):
    with platform_process(command, cwd, env, cwd.parent / "nova-recovery.log") as peer:
        initialize(peer)
        loaded, _ = peer.call("session/load", {"cwd": str(cwd), "sessionId": session,
            "_meta": {OWNER_APPROVAL: True}, "mcpServers": []})
        require(loaded["_meta"]["conversationHistoryLength"] > 0, "Nova load used an empty session")
        return continuation(peer, model, session, history, fixtures, mounted=False)


def candidate(archive, consent):
    architecture, libc = host_architecture()
    with tempfile.TemporaryDirectory(prefix="nova-linux-candidate-") as temporary:
        root = Path(temporary).resolve()
        env = environment(root)
        entry, artifact = stage_candidate(archive, root, architecture)
        node_command = shutil.which("node", path=env["PATH"])
        require(node_command is not None, "Nova candidate requires Node.js")
        node = Path(node_command).resolve(strict=True)
        verify_elf(node, architecture)
        node_version = subprocess.check_output([str(node), "--version"], env=env, text=True,
                                               timeout=10).strip()
        cwd = root / "workspace"
        cwd.mkdir()
        state = Path(env["HOME"]) / ".nova"
        state.mkdir(mode=0o700)
        consent_copy = state / "consent.json"
        consent_copy.touch(mode=0o600)
        consent_copy.write_bytes(consent.read_bytes())
        view = root / "shiju-session-skills-nova"
        view.mkdir(mode=0o700)
        (view / "skills").mkdir(mode=0o700)
        selected = make_skill(root / "local-skills", "selected")
        path = view / "skills" / selected["name"]
        path.symlink_to(selected["path"], target_is_directory=True)
        project = root / ("shiju-project-" + hashlib.sha256(str(cwd).encode()).hexdigest())
        project.mkdir(mode=0o700)
        fixtures = {"skills": {"native": make_skill(state / "skills", "native"),
                               "project": make_skill(project / "skills", "project"),
                               "selected": {**selected, "path": path},
                               "unselected": make_skill(root / "local-skills", "unselected")},
                    "mcp": secrets.token_hex(24)}
        nova.prepare_workspace(cwd)
        model_token, projection_token = secrets.token_hex(32), secrets.token_hex(32)
        with model_server(CandidateHandler, model_token) as model:
            endpoint = f"http://127.0.0.1:{model.server_port}/"
            config = root / "model.json"
            config.touch(mode=0o600)
            config.write_text(json.dumps({"model": nova.MODEL, "endpoint": endpoint}))
            env.update(SHIJU_NOVA_MODEL_CONFIG=str(config), SHIJU_NOVA_RELAY_TOKEN=model_token,
                       ANTHROPIC_AUTH_TOKEN=model_token, ANTHROPIC_API_KEY=model_token,
                       COMPASS_TELEMETRY="false", COMPASS_ERROR_REPORTING="false", DO_NOT_TRACK="1",
                       NODE_OPTIONS="--no-addons", VW_ACP_LAUNCH_REFERENCE=secrets.token_hex(32))
            model.projection_token = projection_token
            server = {"type": "http", "name": PROJECTION, "url": endpoint + f"shiju-vtcode-mcp/{PROJECTION}",
                      "headers": [{"name": "Authorization", "value": "Bearer " + projection_token}]}
            command = [str(node), str(entry), "acp"]
            turns = []
            for phase in ("baseline", "mounted", "rejected", "removed"):
                row, session, history = candidate_turn(command, cwd, env, model, server, fixtures, phase)
                if phase == "mounted":
                    row["recovered_without_mounts"] = recover_without_mounts(
                        command, cwd, env, model, session, history, fixtures,
                    )
                turns.append(row)
        return {"architecture": architecture, "glibc": libc, "node": node_version, "artifact": artifact,
                "scope": "native_candidate", "turns": turns}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True, help="Pinned Nova 1.1.65 npm archive")
    parser.add_argument("--consent", type=Path, required=True, help="Authorized Nova test consent file")
    args = parser.parse_args()
    try:
        report = candidate(args.archive, args.consent)
    except (AssertionError, OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"Nova candidate probe failed ({type(error).__name__})\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
