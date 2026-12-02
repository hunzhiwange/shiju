"""Verify the pinned AutoHand Windows installation and model source gates."""

import json
from pathlib import Path
import secrets
import sys
from urllib.error import HTTPError

from acp_skill_coexistence import correlated_result
from acp_skill_coexistence import autohand as fixture
from verify_acp_skill_coexistence import model_server

AGENT = "autohand"
PROFILE = "acp-autohand"
VERSION = "0.9.11"
INSTALL = f"/desktop/acp-install/{AGENT}"
INSTALL_REPORT = INSTALL + "?report=true"
DEFAULTS = "/global/config/acp/defaults"
INSTALLED = "/global/config/acp/installed"
NO_MODEL_SOURCE = "This CLI has no verified entry point for the selected model source"
OPTIONAL_INSTALL_ENV = {
    "AUTOHAND_SKIP_AHTRACES_INSTALL": "1",
    "AUTOHAND_SKIP_COMPUTER_CONTROL_INSTALL": "1",
}
DIRECT_ARGS = ["--acp", "--set", "features.codeMode=false",
               "--set", "ui.completionReportEnabled=false"]


def verify_install(context, verifier):
    check = verifier.check
    arch = {"x64": "x86_64", "arm64": "aarch64"}[context.architecture]
    contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                     / "windows/autohand.json")
    contract = json.loads(contract_path.read_text(encoding="utf-8"))[arch]
    check(contract["version"] == VERSION, "autohand_contract_version_changed")
    config = context.env.get("VIBEWINDOW_CONFIG_DIR")
    config_root = Path(config) if config else Path(context.env["LOCALAPPDATA"]) / "shiju"
    runtime = config_root / "acp-runtime" / "windows" / f"{AGENT}-{VERSION}-{arch}"
    check(runtime.resolve().is_relative_to(context.root.resolve()) and not runtime.exists(),
          "autohand_install_not_cold")

    instructions = json.loads(context.request(INSTALL))
    check(instructions["supported"] is True and instructions["commands"] == [],
          "autohand_managed_install_not_advertised")
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    check(spec["command"] == "" and not spec.get("args"), "autohand_uninstalled_entry_exposed")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" in report["steps"],
          "autohand_cold_install_failed")
    entry = runtime / "autohand.exe"
    spec = json.loads(context.request(DEFAULTS))[AGENT]
    command = Path(spec["command"])
    check(command.is_absolute() and command.resolve() == entry.resolve()
          and spec["args"] == ["--acp"]
          and all(spec["env"].get(key) == value for key, value in OPTIONAL_INSTALL_ENV.items()),
          "autohand_gateway_entry_mismatch")
    expected = contract["files"]["autohand.exe"]
    check(not verifier.linked(runtime) and entry.is_file() and not verifier.linked(entry)
          and entry.resolve().is_relative_to(context.root.resolve())
          and verifier.pe_architecture(entry) == context.architecture
          and verifier.sha256(entry) == expected,
          "autohand_installed_identity_mismatch")
    check({item.name for item in runtime.iterdir()} == {entry.name},
          "autohand_unreviewed_component_installed")
    check(json.loads(context.request(INSTALLED))[AGENT] is True,
          "autohand_install_not_discovered")

    report = json.loads(context.request(INSTALL_REPORT, method="POST"))
    check(report["success"] is True and "发布托管运行时" not in report["steps"],
          "autohand_install_not_idempotent")

    with entry.open("r+b") as image:
        image.seek(-1, 2)
        original = image.read(1)
        image.seek(-1, 2)
        image.write(bytes([original[0] ^ 1]))
        try:
            image.flush()
            check(json.loads(context.request(INSTALLED))[AGENT] is False,
                  "autohand_tampered_install_discovered")
            report = json.loads(context.request(INSTALL_REPORT, method="POST"))
            check(report["success"] is False
                  and report["message"] == "Windows ACP artifact checksum mismatch",
                  "autohand_tampered_install_not_rejected")
        finally:
            image.seek(-1, 2)
            image.write(original)
    check(json.loads(context.request(INSTALLED))[AGENT] is True,
          "autohand_restored_install_not_discovered")
    context._report["autohand_install"] = {
        "version": VERSION,
        "architecture": context.architecture,
        "entry_sha256": expected,
    }
    return entry


def verify_sources(context, check):
    options = json.loads(context.request(f"/acp-model-source/{AGENT}"))
    sources = options["model_source_capabilities"]
    check(len(sources) == 2
          and {"source": "cli_local", "status": "supported"} in sources
          and {"source": "session_model", "status": "unsupported",
               "reason": "unsupported_cli"} in sources, "autohand_model_source_gate_mismatch")
    session = context.new_session()
    route = f"/session/{session}/acp-model-source" + context.query
    native = {"source": "cli_local"}
    selected = json.loads(context.request(route, {"agent": AGENT, "selection": native},
                                         method="PUT"))
    check(selected["selected_model"] == native, "autohand_cli_local_selection_not_confirmed")
    try:
        context.request(route, {"agent": AGENT, "selection": {
            "source": "session_model", "model": "coexistence-fixture/selected-model",
        }}, method="PUT")
    except HTTPError as error:
        with error:
            check(error.code == 400 and json.loads(error.read(4096)).get("error") == NO_MODEL_SOURCE,
                  "autohand_session_model_wrong_rejection")
    else:
        check(False, "autohand_session_model_not_rejected")
    return session


def verify_native_diagnostics(context, verifier, entry):
    check = verifier.check
    env = {**OPTIONAL_INSTALL_ENV, "PATH": str(Path(context.env["SystemRoot"]) / "System32")}
    evidence = context._report["autohand_stock"] = {"version_process": {}}
    version_home = context.root / "autohand-version"
    version_home.mkdir()
    log = version_home / "version.log"
    with verifier.native_process(
        [str(entry), "--version"], context.workspace,
        {**context.env, **env, "AUTOHAND_HOME": str(version_home)}, log,
        evidence["version_process"],
    ) as (child, _):
        arch = verifier.native_architecture(child.handle)
        check(arch == context.architecture, "autohand_stock_process_wrong_architecture")
        check(child.wait(timeout=20) == 0, "autohand_stock_version_failed")
        evidence["version_process"]["architecture"] = arch
    check(evidence["version_process"].get("remaining_processes") == 0,
          "autohand_stock_version_cleanup_unverified")
    check(log.read_text(encoding="utf-8", errors="replace").strip() == fixture.VERSION,
          "autohand_stock_version_mismatch")
    evidence["version"] = fixture.VERSION

    for name, args in (("default", ["--acp"]), ("direct", DIRECT_ARGS)):
        home = context.root / f"autohand-stock-{name}"
        home.mkdir()
        result = json.loads(context.request(f"/desktop/acp-diagnostic/autohand-stock-{name}", {
            "command": str(entry), "args": args, "env": {**env, "AUTOHAND_HOME": str(home)},
        }))
        statuses = ("connected", "authentication_required", "startup_failed", "handshake_failed",
                    "timed_out", "cancelled")
        evidence[name] = result if result in statuses else "unexpected"
        check(result in ("connected", "authentication_required"), f"autohand_stock_{name}_initialize_failed")


class CodeModeModel:
    def __init__(self, prompt, answer):
        self.prompt = prompt
        self.answer = answer
        self.failure = None
        self.saw_catalog = False
        self.search_id = None
        self.search_completed = False

    def response(self, body):
        if body["model"] != fixture.MODEL:
            raise AssertionError("unexpected AutoHand fixture model")
        if not any(row["role"] == "user" and self.prompt in str(row["content"])
                   for row in body["messages"]):
            return {"content": "Fixture session"}, "stop"
        if self.search_id is not None:
            results = [dict(row, tool_use_id=row["tool_call_id"]) for row in body["messages"]
                       if row["role"] == "tool"]
            correlated_result(results, self.search_id, "read_file")
            self.search_completed = True
            return {"content": self.answer}, "stop"

        tools = {tool["function"]["name"]: tool["function"] for tool in body.get("tools", [])}
        if not {"tool_search", "run_tool_script"}.issubset(tools):
            return {"content": "Fixture session"}, "stop"
        schema = tools["tool_search"]["parameters"]
        if not set(schema.get("required", [])) <= {"query"} <= schema["properties"].keys():
            raise AssertionError("unexpected AutoHand tool search schema")
        self.saw_catalog = True
        self.search_id = "probe_" + secrets.token_hex(12)
        return {"tool_calls": [{
            "index": 0, "id": self.search_id, "type": "function",
            "function": {"name": "tool_search", "arguments": json.dumps({"query": "read_file"})},
        }]}, "tool_calls"


def verify_cli_local_turn(context, verifier, entry, session):
    check = verifier.check
    key = secrets.token_hex(24)
    prompt = "Reply to the private AutoHand fixture " + secrets.token_hex(12)
    answer = "AUTOHAND_WINDOWS_" + secrets.token_hex(12)
    probe = CodeModeModel(prompt, answer)
    with model_server(fixture.Handler, key) as model:
        model.probe = probe
        home = context.root / "autohand-cli-local"
        home.mkdir()
        config = home / "config.json"
        config.write_text(json.dumps({"provider": "openai", "openai": {
            "authMode": "api-key", "apiKey": key, "model": fixture.MODEL,
            "baseUrl": f"http://127.0.0.1:{model.server_port}{fixture.API_PATH}",
        }, "telemetry": {"enabled": False}}), encoding="utf-8")
        context.request("/global/config", {
            "acp": {AGENT: {
                "command": str(entry), "args": ["--acp"],
                "env": {**OPTIONAL_INSTALL_ENV, "AUTOHAND_HOME": str(home),
                        "AUTOHAND_CONFIG": str(config)},
            }},
            "agents": {PROFILE: {"enabled": True, "defaults": {
                "skills": {"mode": "fixed", "value": []},
                "mcp": {"mode": "fixed", "value": []},
            }}},
        }, method="PATCH")
        stream = context.request("/chat/stream" + context.query, {
            "session_id": session, "agent": PROFILE, "acp_model_source": "cli_local",
            "options": {"full_access": False, "cwd": str(context.workspace)},
            "messages": [{"role": "user", "content": prompt}],
        }, sse=True)
    check(probe.saw_catalog, "autohand_default_code_mode_catalog_missing")
    check(probe.failure is None and probe.search_completed,
          "autohand_default_code_mode_search_result_missing")
    counts = verifier.stream_counts(stream)
    events = verifier.stream_events(stream)
    text = "".join(event["delta"] for event in events if event["type"] == "chat.delta")
    check(answer in text, "autohand_cli_local_loopback_reply_missing")
    options = json.loads(context.request(f"/session/{session}/acp-options" + context.query))
    check(options["acp_model_source"] == "cli_local"
          and options["selected_model"] == {"source": "cli_local"}, "autohand_cli_local_readback_changed")
    context._report["autohand_cli_local"] = {
        "upstream": "loopback", "code_mode_catalog": True,
        "search_id": context.redact_id(probe.search_id), **counts,
    }


def run(context):
    # Match the verifier's Failure class when its entry script runs as __main__.
    verifier = sys.modules[type(context).__module__]
    entry = verify_install(context, verifier)
    session = verify_sources(context, verifier.check)
    verify_native_diagnostics(context, verifier, entry)
    verify_cli_local_turn(context, verifier, entry, session)
    verifier.check(False, "autohand_windows_reviewed_session_model_unavailable")
