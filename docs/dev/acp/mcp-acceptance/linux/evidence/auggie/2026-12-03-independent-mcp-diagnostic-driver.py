def run_mcp_diagnostic(context):
    results = {phase: blocked("capability_unverified") for phase in PHASES}
    results["cli_local"] = blocked("credential_unavailable")  # Never an offline-model prerequisite.
    manifest = json.loads((auggie.PATCH_DIR / "linux-runtime.json").read_text())
    policy, token = context.root / "mcp-access.json", secrets.token_urlsafe(32)
    context.env["SHIJU_AGENT_APPS_ACCESS_FILE"] = str(policy)
    # Enable only the closed protocol labels, never general ACP payload logs.
    context.env["RUST_LOG"] = "vw_acp::protocol_boundary=debug"
    context.start_gateway()
    runtime, target = install_runtime(context, manifest)
    results["installation"] = {"status": "passed"}
    with platform_process([str(runtime / "auggie"), "--acp"], context.workspace, context.env,
                          context.root / "auggie-native.log") as native:
        hello, _ = native.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
        context.effect("launch", hello.get("protocolVersion") == 1)
    service = context.counter_mcp_service()
    query = "?" + urlencode({"directory": str(context.workspace)})
    with model_server(service.handler(LinuxModelHandler), secrets.token_hex(24)) as server:
        server.probe = ChatProbe()
        spec = get(context, "session_model", "/global/config/acp/defaults")["auggie"]
        context.request("session_model", "/global/config", {
            "workspace_dir": str(context.workspace), "acp": {"auggie": spec},
            "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "auggie"},
                "defaults": {"skills": {"mode": "fixed", "value": []}, "mcp": {"mode": "fixed", "value": []}}}},
            "providers": {PROVIDER: {"api": f"http://127.0.0.1:{server.server_port}/v1", "adapter": "openai-compatible",
                "models": {auggie.MODEL: {"status": "active", "tool_call": True, "limit": {"context": 100000, "output": 1024}}}}},
        }, method="PATCH")
        connection = get(context, "session_model", "/provider/connections", {
            "provider_id": PROVIDER, "method_id": "api-key", "input": {"key": server.key}})["connection"]
        identifier = connection["connection_id"]
        get(context, "session_model", f"/provider/connections/{identifier}/select", method="POST")
        capabilities = get(context, "session_model", "/acp-model-source/auggie")["model_source_capabilities"]
        context.check("session_model", {"source": "session_model", "status": "supported"} in capabilities)
        session = select_session(context, "session_model", query)["id"]
        mounts(context, query, server, target, service, policy, token)
        results['mounts'] = results['approval'] = {'status': 'passed'}
        context.close_gateway()
        context.effect('cleanup', not context.cleanup_failed)
        results['cleanup'] = {'status': 'passed'}
    return results
