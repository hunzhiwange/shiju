"""Check the bundled Employee ACP and its authenticated gateway boundary."""

import json
from pathlib import Path
import sys
from urllib.error import HTTPError


AGENT = "employee-acp"
PROFILE = "acp-employee-acp"
CONTRACT = (Path(__file__).resolve().parents[2]
            / "crates/libs/acp-agent-registry/src/managed_runtime/windows/employee-acp.json")
ARCHITECTURES = {"x64": "x86_64", "arm64": "aarch64"}


def gateway_image(context, acceptance):
    import cargo_slot as win

    ctypes, types = win.C, win.W
    handle = win.require_win(
        win.open_process(win.PROCESS_QUERY_LIMITED_INFORMATION, False, context.gateway_pid)
    )
    try:
        acceptance.check(acceptance.native_architecture(handle) == context.architecture,
                         "employee_gateway_architecture")
        query = win.win_api(
            "QueryFullProcessImageNameW", types.BOOL, types.HANDLE, types.DWORD,
            types.LPWSTR, ctypes.POINTER(types.DWORD),
        )
        path = ctypes.create_unicode_buffer(32768)
        length = types.DWORD(len(path))
        win.require_win(query(handle, 0, path, ctypes.byref(length)))
        return Path(path.value)
    finally:
        win._winapi.CloseHandle(handle)


def reject(context, acceptance, route, *, method, status, reason, category, body=None):
    try:
        context.request(route, body, method)
    except HTTPError as error:
        with error:
            acceptance.check(error.code == status, category)
            response = json.loads(error.read(65537))
            acceptance.check(reason in response.get("error", ""), category)
    else:
        raise acceptance.Failure(category)


def run(context):
    # Use the running verifier's Failure type when it was launched as __main__.
    acceptance = sys.modules[type(context).__module__]
    check = acceptance.check
    contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
    entry = contract[ARCHITECTURES[context.architecture]]
    check(contract["key"] == AGENT and entry["status"] == "authenticated_host"
          and entry["subcommand"] == AGENT, "employee_contract")
    binary = gateway_image(context, acceptance)
    check(binary.name.lower() == entry["binary"], "employee_wrong_bundled_image")
    log = context.root / "employee-help.log"
    command = [str(binary), entry["subcommand"], "--help"]
    with acceptance.native_process(command, context.workspace, context.env, log, {}) as (child, _):
        check(child.wait(timeout=10) == 0, "employee_cli_entry")
    help_output = log.read_bytes()
    check(all(option in help_output for option in
              (b"--employee-id", b"--employee-kind", b"--state-dir", b"--account-scope")),
          "employee_cli_arguments")
    log = context.root / "employee-no-account.log"
    command = [str(binary), entry["subcommand"], "--employee-id", "fixture",
               "--employee-kind", "private", "--state-dir", str(context.root / "employee-state"),
               "--account-scope", "fixture"]
    with acceptance.native_process(command, context.workspace, context.env, log, {}) as (child, _):
        check(child.wait(timeout=10) != 0, "employee_cli_missing_account_accepted")
    check(b"SHIJU_EMPLOYEE_ACP_CREDENTIAL" in log.read_bytes(),
          "employee_cli_missing_account_refusal")

    install = "/desktop/acp-install/" + AGENT
    instructions = json.loads(context.request(install))
    installed = json.loads(context.request("/global/config/acp/installed"))
    check(installed.get(AGENT) is True, "employee_bundled_discovery")
    check(instructions["supported"] is False and instructions["commands"] == [],
          "employee_install_advertised")
    reject(context, acceptance, install, method="POST", status=400, reason="数字员工 ACP 由认证宿主提供",
           category="employee_installer_refusal")
    diagnostic = context.request("/desktop/acp-diagnostic/" + AGENT, {"builtin": AGENT})
    check(json.loads(diagnostic) == "connected", "employee_stdio_initialize")

    capabilities = json.loads(context.request("/acp-model-source/" + AGENT))
    sources = capabilities.get("model_source_capabilities", [])
    check({item["source"] for item in sources} == {"cli_local", "session_model"}
          and all(item["status"] == "unsupported" for item in sources)
          and not capabilities["options"], "employee_generic_model_advertised")
    session = context.new_session()
    reject(context, acceptance, f"/session/{session}/acp-model-source" + context.query, method="PUT",
           status=400, reason="no verified entry point for the selected model source",
           category="employee_model_selection_refusal",
           body={"agent": AGENT, "selection": {"source": "session_model"}})

    reserved_launches = {
        AGENT: {"command": "fixture.exe", "args": [], "env": {}},
        "employee-probe-custom": {
            "command": "fixture.exe", "args": [],
            "env": {"Shiju_Employee_Acp_Credential": "synthetic"},
        },
    }
    for agent, launch in reserved_launches.items():
        reject(context, acceptance, "/global/config", method="PATCH", status=400,
               reason="launch configuration is reserved", category="employee_launch_override",
               body={"acp": {agent: launch}})

    target = {"kind": "private", "employee_id": "fixture"}
    chat = {"agent": PROFILE,
            "messages": [{"role": "user", "content": "employee acceptance fixture"}]}
    route = "/chat/stream" + context.query
    reject(context, acceptance, route, method="POST", status=401,
           reason="Employee ACP requires the current SHIJU account",
           category="employee_missing_account_refusal",
           body={**chat, "options": {"employee_target": target}})

    # The generic deep suite requires executing tools and MCP that this agent rejects.
    # Keep the diagnostic/control checks above separate from an authenticated turn.
    raise acceptance.Failure("employee_authenticated_turn_evidence_required")
