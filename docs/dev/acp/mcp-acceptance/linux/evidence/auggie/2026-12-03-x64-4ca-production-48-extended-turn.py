def turn(context, phase, query, session, server, target, previous=(), *, cancel=False, probe=None,
         counter_service=None, rejected=False):
    probe = server.probe = probe or ChatProbe(previous)
    decisions, seen = [], set()
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(context.request, phase, "/chat/stream" + query,
                              body(context, session, probe.prompt),
                              extra_headers={"X-VW-Stream-Request-ID": request_id}, timeout=660)
        try:
            # Repeated artifact checks in the debug gateway exceeded 90 seconds
            # on ARM64. Keep startup bounded separately from cancellation below.
            deadline = time.monotonic() + 600
            while not probe.started.wait(0.05):
                if pending.done():
                    complete(context, phase, pending.result(), probe.reply)
                    context.check(phase, False)
                context.check(phase, time.monotonic() < (deadline if probe.round45_first_model_at is None else probe.round45_first_model_at + 180))
                if counter_service is not None:
                    for row in get(context, "approval", "/permission" + query):
                        if row["session_id"] != session or row["id"] in seen:
                            continue
                        metadata = row["metadata"]
                        context.check("approval", metadata.get("requested_channel") == "desktop-acp")
                        name = probe.permission(metadata)
                        context.check("approval", name is not None)
                        decision = "reject" if rejected and name == "read_probe" else "once"
                        context.check("approval", get(context, "approval", f"/permission/{row['id']}/reply" + query,
                                      {"reply": decision}) is True)
                        seen.add(row["id"])
                        decisions.append((name, decision))
            observe(context, target)
            if counter_service is not None:
                context.observe_counter_mcp(counter_service, approved=not rejected,
                    read_call_id=probe.ids["read_probe"], counter_call_id=probe.ids["execution_count"], model=auggie.MODEL)
            if cancel:
                stopped = get(context, phase, f"/chat/stream/{request_id}/stop" + query, {}, method="POST")
                context.check(phase, stopped["cancelled"] is True)
                rows = events(pending.result(timeout=15))
                context.effect(phase, sum(row.get("type") == "chat.error" and row.get("error") == "cancelled"
                                          for row in rows) == 1 and all(row.get("type") != "chat.done" for row in rows))
            else:
                probe.release.set()
                complete(context, phase, pending.result(timeout=30), probe.reply)
            context.check(phase, probe.requests > 0 and probe.failure is None)
        except BaseException:
            probe.release.set()
            stop_failed_turn(context, phase, query, request_id, pending)
            raise
        finally:
            probe.release.set()
    if phase == "session_model":
        context.observe_loopback_model(phase, probe, after=0, model=auggie.MODEL)
    summary = get(context, "launch", f"/session/{session}/ui/summary" + query)
    context.check("launch", summary.get("full_access") is False
                   and summary.get("agent_binding", {}).get("agent") == PROFILE
                   and summary.get("agent_binding", {}).get("acp_agent") == "auggie")
    return probe.reply, decisions
