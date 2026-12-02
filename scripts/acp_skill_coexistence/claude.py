"""Claude 0.26.0 native Messages and project Skill probe."""
import hashlib
import json
import platform
import secrets
import shutil
import subprocess
from http.server import BaseHTTPRequestHandler
from pathlib import Path

from acp_skill_mount_claude import messages_wire
from verify_acp_integration import require
from verify_acp_model_source import ROOT, claude_sdk_identity, locate

from . import correlated_result

MODEL = "claude-sonnet-4-6"
ADAPTER = "anthropic"
API_PATH = "/v1"
TRANSPORT = "stdio"
MCP_TOOL = "mcp__coexistence__read_probe"
NATIVE_DIR = ".claude/skills"

LINUX_ENGINES = {
    "x86_64": ("x64", "cca43053f062949495596b11b6fd1b59cf79102adb13bacbe66997e6fae41e4a"),
    "aarch64": ("arm64", "382aa73ea4b07fd8d698e3159b5ef9e1b8739fae7505ba8ddd28b8a6a62819ce"),
}
ADAPTER_PACKAGE = "@agentclientprotocol/claude-agent-acp"
SDK_PACKAGE = "@anthropic-ai/claude-agent-sdk"


def linux_pins(architecture, effort):
    arch, _ = LINUX_ENGINES[architecture]
    if effort:
        return (f"{ADAPTER_PACKAGE}@0.31.0", f"{SDK_PACKAGE}@0.2.119",
                f"{SDK_PACKAGE}-linux-{arch}@0.2.119")
    return (f"{ADAPTER_PACKAGE}@0.26.0", f"{SDK_PACKAGE}@0.2.96")


def linux_identity(command, modules, architecture, env, *, effort):
    """Verify packages in the fixture's flat, private npm installation before probing Code."""
    # Import here so the Darwin coexistence driver has no dependency on the Linux runner.
    from verify_acp_linux_backend import sha256, verify_elf

    package, sdk = modules / ADAPTER_PACKAGE, modules / SDK_PACKAGE
    entry, engine = package / "dist/index.js", sdk / "cli.js"
    require(command.resolve(strict=True) == entry and entry.is_file(), "unexpected Claude npm entry")
    pins = linux_pins(architecture, effort)
    specs = [(package / "package.json", pins[0]), (sdk / "package.json", pins[1])]
    cli_release = "2.1.119" if effort else "2.1.96"
    arch, digest = LINUX_ENGINES[architecture]
    engine_package = f"{SDK_PACKAGE}-linux-{arch}"
    require(not any((root / "node_modules" / SDK_PACKAGE).exists()
                    for root in (package / "dist", package, package.parent)),
            "unexpected nested Claude SDK")
    for root in (package / "dist", package, sdk):
        require(not any((root / "node_modules" / name).exists()
                        for name in (engine_package, engine_package + "-musl")),
                "unexpected nested Claude engine")
    require(not (modules / (engine_package + "-musl")).exists(), "unexpected Claude musl engine")
    if effort:
        engine = modules / engine_package / "claude"
        specs.append((engine.parent / "package.json", pins[2]))
        checks = {
            package / "package.json": "fa3ff61211b3af3de18b57cf11575c1c4da823af99d154aae454c68e248e1ed5",
            entry: "0aa4c4255951db9614d2867df5e905e23167bb581d1391da50995c6491262239",
            package / "dist/acp-agent.js": "1991036d67914038fee7526c2de89e4413cffaf7a1ffb705f2f03a1f8a65d1d8",
            package / "dist/lib.js": "82ed7ebb6256eda8d27db24a5fcfbf0f8855c93abb0384708f5d029c2c03b8e2",
            package / "dist/settings.js": "f46dc3041f4d658b1d3363c19e398605c407a3e66f7edf49ac016e5965176d26",
            package / "dist/tools.js": "e4bb209c6cf52319b3c8af6c2e3bc1a165a728fa3406b9c1136949d9fa3bb3",
            sdk / "package.json": "2db10595bb1769d0bc0250cfdef1d3200b0391e1b7b219d4df69d537a6ec9a55",
            sdk / "sdk.mjs": "cabbcc5ba1703b6e31c04051a78875fc778795e88dbddb84f2b98ff4f3cf4d16",
            sdk / "manifest.json": "cc7ca0fd459d886212e363d4ad439f6c61e26d30fb00bc9bfc4ada9228fc0676",
            engine: digest,
        }
    else:
        require(not (modules / engine_package).exists(), "legacy SDK must use bundled cli.js")
        reviewed = legacy_hashes()
        checks = {
            ((sdk / relative.split(SDK_PACKAGE + "/", 1)[1]) if relative.startswith("node_modules/")
             else package / relative): digest
            for relative, digest in reviewed.items()
        }
        checks.update({
            package / "dist/lib.js": "0d80ee1628ae07d4dc7e17a1a59635ad491c6bacdd0d9b7601c3c2a13b5ca45f",
            package / "dist/settings.js": "9bf60a23f0b9dbb4f159f6b6bbb9d334d6f0cb0d9ca5c9531d923635b56a35bb",
            package / "dist/tools.js": "e3fef100a075f727824cc37dbb9629089bab9760c1efc0f761dfe698f75be630",
            sdk / "package.json": "c478cf463b38e9b289e5b16640d60a39b1d2a1528e94b1f7d2578c8754064d9c",
            sdk / "sdk.mjs": "d4b7aa175a37db7835d354fbdd8a6a0c03ad6a11ab32842d5362531b20ccd35b",
        })
    checks[package / "dist/utils.js"] = "2a7cc008c0c0614420ec182e0c680a67a06efdfe3a78960ebebcb032326f06c6"
    for manifest, pin in specs:
        metadata = json.loads(manifest.read_text())
        require((metadata["name"], metadata["version"]) == tuple(pin.rsplit("@", 1)),
                "unexpected Claude package identity")
    require(json.loads((sdk / "package.json").read_text())["claudeCodeVersion"] == cli_release,
            "unexpected SDK-declared Claude Code release")
    for path, expected in checks.items():
        require(path.is_file() and not path.is_symlink() and sha256(path) == expected,
                "Claude artifact digest differs from reviewed release")
    node = shutil.which("node", path=env["PATH"])
    require(node is not None, "Claude requires Node")
    if effort:
        verify_elf(engine, architecture)
    result = subprocess.run([*([] if effort else [node]), str(engine), "--version"],
                            env=env, stdin=subprocess.DEVNULL, capture_output=True,
                            timeout=20, check=True)
    require(result.stdout.split()[:1] == [cli_release.encode()], "unexpected Claude Code version")
    return engine


def legacy_hashes():
    evidence = json.loads((ROOT / "docs/vibewindow/acp-skill-mounts/evidence/claude.json").read_text())
    return {label.split("/claude-agent-acp/", 1)[1]: digest
            for label, digest in evidence["identity"]["sha256"].items()}


def launch(env):
    require((platform.system(), platform.machine()) == ("Darwin", "arm64"), "unreviewed Claude platform")
    manifest = json.loads((ROOT / "docs/shiju/acp-model-source/cli-versions.json").read_text())
    entry = next(item for item in manifest["entries"] if item["key"] == "claude")
    spec = locate(entry, env)
    package = Path(spec["command"]).resolve().parents[1]
    hashes = {}
    for relative, digest in legacy_hashes().items():
        actual = hashlib.sha256((package / relative).read_bytes()).hexdigest()
        require(actual == digest, "Claude artifact digest differs from reviewed release")
        hashes[relative] = actual
    identity = claude_sdk_identity(spec["command"], entry, env)
    require(identity == {"adapter": "0.26.0", "sdk": "0.2.96", "engine": "2.1.96"},
            "Claude version differs from coexistence pin")
    return spec, dict(identity, sha256=hashes)


class Probe:
    """Map observed tool declarations and Messages results to the next read-only action."""
    def __init__(self, fixtures, mounted, rejected):
        self.fixtures = fixtures
        self.mounted = mounted
        self.rejected = rejected
        self.requests = 0
        self.calls = {}
        self.completed = {}
        self.failure = None
        self.mcp_pending = None

    def response(self, body):
        # The relay's upstream model ID must match the configured fixture model.
        require(body["model"] == MODEL, "unexpected upstream model")
        tools = {tool["name"]: tool for tool in body.get("tools", [])}
        messages = body["messages"]
        self.requests += 1
        if self.requests == 1:
            catalog = json.dumps([body.get("system"), messages, list(tools.values())])
            for kind, skill in self.fixtures["skills"].items():
                discovered = kind == "native" or (kind == "selected" and self.mounted)
                require((skill["name"] in catalog) == discovered, f"unexpected {kind} skill catalog")
                require(skill["body"] not in catalog and skill["attachment"] not in catalog,
                        "skill content appeared before activation")
            require(self.fixtures["mcp"] not in catalog, "MCP value appeared before invocation")
            require((MCP_TOOL in tools) == self.mounted, "unexpected MCP tool catalog")

        for kind in ("native", "selected"):
            if kind == "selected" and not self.mounted:
                break
            skill = self.fixtures["skills"][kind]
            if kind not in self.calls:
                name = skill["name"] if kind == "native" else "shiju-session-skills:" + skill["name"]
                return self.call(tools, kind, "Skill", {"skill": name})
            read = kind + "_read"
            if read not in self.calls:
                expansion = self.activation(messages, kind, skill)
                # Use the directory emitted by the native expansion. The selected
                # fixture is read from the plugin's session projection.
                lines = expansion.splitlines()
                prefix = "Base directory for this skill: "
                base = next((Path(line[len(prefix):]) for line in lines if line.startswith(prefix)), None)
                require(base is not None and base.is_absolute(), "skill expansion lacks a base directory")
                path = base / "references/value.txt"
                require(base.name == skill["name"] and base.resolve() == skill["path"].resolve(),
                        "unexpected skill read target")
                if kind == "selected":
                    require(base.parent.name == "skills" and
                            base.parent.parent.name.startswith("shiju-session-skills-"),
                            "selected skill bypassed the session view")
                return self.call(tools, read, "Read", {"file_path": str(path)})
            correlated_result(self.results(messages), self.calls[read], skill["attachment"])
            self.completed[read] = self.calls[read]
        if self.mounted:
            if "mcp" not in self.calls:
                response = self.call(tools, "mcp", MCP_TOOL, {})
                self.mcp_pending = self.calls["mcp"]
                return response
            correlated_result(self.results(messages), self.calls["mcp"],
                              "User refused permission to run tool" if self.rejected else self.fixtures["mcp"],
                              rejected=self.rejected)
            self.completed["mcp"] = self.calls["mcp"]
            self.mcp_pending = None
        return {"content": "COEXISTENCE_DONE"}

    @staticmethod
    def results(messages):
        return [block for message in messages if message["role"] == "user"
                and isinstance(message["content"], list) for block in message["content"]
                if block["type"] == "tool_result"]

    def activation(self, messages, kind, skill):
        call_id = self.calls[kind]
        result = correlated_result(self.results(messages), call_id, "Launching skill:")
        # Claude serializes the Skill body as a user expansion after the launch
        # result. Bind it to that result before considering another tool block.
        after_launch = False
        for message in messages:
            content = message["content"]
            blocks = content if isinstance(content, list) else [{"type": "text", "text": content}]
            for block in blocks:
                if block["type"] == "tool_result":
                    after_launch = block == result
                elif after_launch and block["type"] == "text" and message["role"] == "user":
                    if skill["body"] in block["text"]:
                        self.completed[kind] = call_id
                        return block["text"]
                elif block["type"] == "tool_use":
                    after_launch = False
        raise AssertionError(f"{kind} skill body missing from native continuation")

    def call(self, tools, kind, name, arguments):
        require(name in tools, f"{kind} tool missing from native catalog")
        schema = tools[name]["input_schema"]
        require(set(arguments) <= set(schema.get("properties", {}))
                and set(schema.get("required", ())) <= set(arguments), f"{kind} tool schema changed")
        call_id = "toolu_" + secrets.token_hex(12)
        self.calls[kind] = call_id
        return {"tool_calls": [{"id": call_id, "function": {
            "name": name, "arguments": json.dumps(arguments)}}]}

    def approves(self, metadata):
        return (self.mcp_pending is not None and metadata.get("title") == MCP_TOOL
                and metadata.get("arguments") in ({}, None))


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def authorized(self):
        return (self.headers.get("x-api-key") == self.server.key
                or self.headers.get("Authorization") == "Bearer " + self.server.key)

    def do_POST(self):
        fixture = self.server.probe
        code = 200
        content_type = "application/json"
        data = b'{"input_tokens": 1}'
        try:
            require(self.authorized(), "unauthenticated model request")
            size = int(self.headers["Content-Length"])
            require(0 < size <= 8_000_000, "invalid model request size")
            body = json.loads(self.rfile.read(size))
            route = self.path.split("?", 1)[0]
            if route == "/v1/messages":
                response, wire = messages_wire(fixture.response(body), body["model"])
                if body.get("stream"):
                    data, content_type = wire, "text/event-stream"
                else:
                    data = json.dumps(response).encode()
            else:
                require(route == "/v1/messages/count_tokens", "unexpected model protocol")
        except AssertionError as error:
            fixture.failure = fixture.failure or str(error)
            code, data = 422, b'{"error":"probe rejected model request"}'
        except (KeyError, TypeError, ValueError):
            fixture.failure = fixture.failure or "invalid Messages envelope"
            code, data = 422, b'{"error":"invalid Messages envelope"}'
        self.send_response(code)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
