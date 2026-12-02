"""Check the pinned Windows CLI and the Copilot gateway capability boundary."""

import json
from pathlib import Path
import re
import secrets
import sys
from types import SimpleNamespace
from urllib.error import HTTPError

from acp_skill_coexistence import copilot as chat_fixture
from verify_acp_model_source import isolated_environment
from verify_acp_skill_coexistence import model_server

AGENT = "copilot"
VERSION = "1.0.105"
ENTRY = "copilot.exe"
ARGS = ["--acp", "--stdio", "--no-auto-update"]
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_REPORT = INSTALL + "?report=true"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体"
DEEP_BLOCKER = "copilot_windows_reviewed_session_model_unavailable"


def verify_install(context, verifier):
    check = verifier.check
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    path = (verifier.ROOT
            / "crates/libs/acp-agent-registry/src/managed_runtime/windows/copilot.json")
    contract = json.loads(path.read_text(encoding="utf-8"))
    target = contract[arch]
    check(contract["key"] == AGENT and target["status"] == "reviewed"
          and target["version"] == VERSION and target["bin"] == ENTRY
          and target["args"] == ARGS and set(target["files"]) == {ENTRY},
          "copilot_release_contract_changed")

    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "copilot_install_not_cold")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "copilot_managed_install_not_advertised")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args"), "copilot_uninstalled_entry_exposed")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "copilot_cold_install_failed")
    entry = runtime / ENTRY
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve() and spec["args"] == ARGS,
          "copilot_gateway_entry_mismatch")
    digest = target["files"][ENTRY]
    check(not verifier.linked(runtime) and entry.is_file() and not verifier.linked(entry)
          and entry.resolve().is_relative_to(context.root.resolve())
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == digest
          and {item.name for item in runtime.iterdir()} == {ENTRY},
          "copilot_installed_identity_mismatch")
    check(json.loads(context.request(INSTALLED))[AGENT] is True, "copilot_install_not_discovered")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "copilot_install_not_idempotent")
    verify_tamper_rejection(context, entry, check)

    receipt = {"architecture": context.architecture, "version": VERSION, "entry_sha256": digest,
               "archive_sha256": target["archive_sha256"]}
    log = context.root / "copilot-version.log"
    with verifier.native_process(
        [str(entry), "--no-auto-update", "--version"], context.workspace, context.env, log, receipt,
    ) as (child, _job):
        check(verifier.native_architecture(child.handle) == context.architecture,
              "copilot_version_process_architecture_mismatch")
        check(child.wait(timeout=20) == 0, "copilot_version_failed")
    output = log.read_text(encoding="utf-8", errors="replace")
    check(re.search(rf"(?<![\w.]){re.escape(VERSION)}(?![\w.])", output) is not None,
          "copilot_version_mismatch")
    check(receipt.get("remaining_processes") == 0, "copilot_version_cleanup_unverified")
    context._report["copilot_install"] = receipt
    return entry


def verify_tamper_rejection(context, entry, check):
    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        try:
            image.seek(-1, 2)
            image.write(bytes([original[0] ^ 1]))
            image.flush()
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "copilot_tampered_install_discovered")
            report = json.loads(context.request(INSTALL_REPORT, method="POST"))
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "copilot_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(json.loads(context.request(INSTALLED))[AGENT] is True,
          "copilot_restored_install_not_discovered")


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(len(sources) == 2
          and {"source": "cli_local", "status": "supported"} in sources
          and {"source": "session_model", "status": "unsupported",
               "reason": "unsupported_cli"} in sources, "copilot_model_source_gate_mismatch")
    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    native = {"source": "cli_local"}
    selected = json.loads(context.request(route, {"agent": AGENT, "selection": native}, method="PUT"))
    check(selected["selected_model"] == native, "copilot_cli_local_selection_not_confirmed")

    try:
        context.request(route, {"agent": AGENT, "selection": {"source": "session_model"}}, method="PUT")
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                  "copilot_session_model_wrong_rejection")
    else:
        check(False, "copilot_session_model_not_rejected")
    return session


class NativeChatProbe(chat_fixture.Probe):
    def __init__(self, filename, marker):
        super().__init__({}, mounted=False, rejected=False)
        self.filename = filename
        self.marker = marker
        self.prompts = [f"Copilot Windows fixture {secrets.token_hex(12)}" for _ in range(2)]
        self.replies = [f"COPILOT_WINDOWS_{secrets.token_hex(12)}" for _ in range(2)]
        self.observed_turns = set()

    def response(self, body):
        if body["model"] != chat_fixture.MODEL:
            raise AssertionError("unexpected Copilot native model")
        messages = body["messages"]
        users = json.dumps([row["content"] for row in messages if row["role"] == "user"])
        self.requests += 1
        if self.prompts[0] not in users:
            return {"content": "Fixture helper response"}, "stop"
        if body.get("stream") is not True:
            raise AssertionError("Copilot turn did not request streaming")
        second_turn = self.prompts[1] in users
        if "view" not in self.calls:
            tools = {item["function"]["name"]: item["function"] for item in body.get("tools", [])}
            return self.call(tools, "view", "view", {"path": self.filename})
        if self.marker not in self.result(messages, "view"):
            raise AssertionError("Copilot tool result omitted the fixture content")
        if second_turn and not any(
            row["role"] == "assistant" and self.replies[0] in json.dumps(row.get("content"))
            for row in messages
        ):
            raise AssertionError("Copilot second turn omitted the first reply")
        index = int(second_turn)
        self.observed_turns.add(index)
        return {"content": self.replies[index]}, "stop"


def verify_native_chat(context, verifier, entry, session):
    check = verifier.check
    releases = json.loads(
        (verifier.ROOT / "docs/shiju/acp-model-source/cli-versions.json").read_text(encoding="utf-8")
    )
    release = next(row for row in releases["entries"] if row["key"] == AGENT)
    marker = secrets.token_hex(24)
    note = context.workspace / "copilot-model-probe.txt"
    note.write_text(marker, encoding="ascii")
    probe = NativeChatProbe(note.name, marker)
    key = secrets.token_hex(24)
    profile = "copilot-windows-model-probe"
    with model_server(chat_fixture.Handler, key) as model:
        model.probe = probe
        fixture = SimpleNamespace(
            url=f"http://127.0.0.1:{model.server_port}", key=key, models=[chat_fixture.MODEL],
        )
        env = isolated_environment(release, context.root / "copilot-cli-local", fixture, "cli-local")
        env.update(COPILOT_OFFLINE="true", COPILOT_AUTO_UPDATE="false")
        context.request("/global/config", {
            "acp": {AGENT: {"command": str(entry), "args": ARGS, "env": env}},
            "agents": {profile: {"enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
                                "defaults": {"skills": {"mode": "fixed", "value": []},
                                             "mcp": {"mode": "fixed", "value": []}}}},
        }, method="PATCH")
        for index, prompt in enumerate(probe.prompts):
            stream = context.request("/chat/stream" + context.query, {
                "session_id": session, "agent": profile, "acp_model_source": "cli_local",
                "options": {"full_access": False, "cwd": str(context.workspace)},
                "messages": [{"role": "user", "content": prompt}],
            }, sse=True)
            verifier.stream_counts(stream)
            text = "".join(event["delta"] for event in verifier.stream_events(stream)
                           if event["type"] == "chat.delta")
            check(probe.replies[index] in text, "copilot_cli_local_reply_missing")
    check(probe.failure is None and probe.observed_turns == {0, 1}
          and set(probe.completed) == {"view"}, "copilot_cli_local_continuation_missing")
    options = json.loads(context.request(f"/session/{session}/acp-options" + context.query))
    check(options["selected_model"] == {"source": "cli_local"},
          "copilot_cli_local_model_source_changed")
    context._report["copilot_cli_local"] = {
        "protocol": "chat", "authenticated": True, "turns": 2, "inference_requests": probe.requests,
        "tool_call_id": context.redact_id(probe.completed["view"]), "tool_result_replayed": True,
    }


def run(context):
    verifier = sys.modules[type(context).__module__]
    entry = verify_install(context, verifier)
    session = verify_sources(context, verifier.check)
    verifier.check(context.model == "loopback", "copilot_cli_local_probe_requires_loopback")
    verify_native_chat(context, verifier, entry, session)
    verifier.check(False, DEEP_BLOCKER)
