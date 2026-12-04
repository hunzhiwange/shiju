#!/usr/bin/env python3
"""Round 53: reviewed MCP preflight and complete QEMU regression.

The 600 second allowance ends at the first authenticated model POST. Later tool
observation keeps its 180 second bound. Cancellation still waits 15 seconds,
and normal completion after releasing the model waits 30.
This fixture changes no gateway, authentication, artifact or approval policy.
"""
import argparse
import hashlib
import os
import re
import threading
from pathlib import Path

BINARY_ROLES = ("shiju", "acp", "aionrs-acp")
SOURCE_SHA256 = {
    "patches/acp-model-source/auggie/linux-runtime.json": "84ed183970fba96726ef7c1f55c8f9548371df082a45b84f6a99072085c7413d",
    "scripts/acp_skill_coexistence/auggie.py": "f4bd816c2a0b42fb30aa241a27df1b8a2bd3ad708b115c22c63686b60d12c79f",
    "scripts/acp_skill_coexistence/auggie_linux_acceptance.py": "58c8cf4e69abe0b51eec8242ec0dcace0dc2766090fefd534a8bcfaac21fd1ba",
    "scripts/verify_acp_linux_backend.py": "a32a6dbe2c69de90fb01ba8a722b0d4d13e94864f771793e731801a7c9912f20",
    "scripts/verify_acp_approval.py": "fdd256158f1f6ebb1b5ed4c0b3d5dc9e20e870973afb19bc8fa934ec4746e49e",
    "crates/libs/model-transport/src/relay_diagnostics.rs": "ed687d659d41e7ac3dd0f4e377c92541ebadf645c75017c2d67477f491ca6ece",
    "crates/libs/llm-runtime/src/acp/model_source/drivers/auggie.rs": "003489c3ddcd9bd9e76185de7bfa9b5e92bdda3ffac8b5b02edd3e0048da9b08",
    "crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs": "e59bd4a61803184e12356d344a4b890fddf9648824666f9eddd8137f7fb15b35",
    "crates/libs/llm-runtime/src/acp/model_source/drivers/linux/auggie.rs": "3c08f98d8bdd58b04429b90d4dd9d519524f8695fc17410de0e17a17de5b670f",
    "crates/libs/llm-runtime/src/acp/model_source/profile.rs": "1c3a44672738609488e929471a11cd7692804443fecb5e68ca10ded84f72f04b"
}
REVIEW_SOURCE_SHA256 = {
    "19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2": {
        "crates/vw-agent/src/session/processor/runner.rs": "ab1d2a49960a0de01411e58c78e14daa61d61f3b4c5e68a883ff52aaee29d62c",
        "crates/vw-agent/src/session/llm/acp/config.rs": "e2450ba8393a4f5693d3d3d951f355514937472efe794f2ee38941134cafe37f",
        "crates/vw-agent/src/agent_apps/mcp/acp_mount_reviewed.rs": "56a2afaf91e0161d0b2405166ba2bc23c08759d77e4fe67a1c76d48f68c030a3",
        "crates/vw-agent/src/session/llm/acp/model_source/mod.rs": "5a9b743bef2ed09592abc589faddf512b14d2e9d800d6ec7a9c433af7f1115de",
        "crates/libs/gateway-session/src/stream.rs": "fc4d9a5e1f4cdd12b37ddfc7c2d75aef98e8ec63e67f9ab4bee068e8b5af8ece",
        "crates/libs/gateway-session/src/prompt_adapter.rs": "ed3775129dcc892e08f1d8a3663d5a5d89eb84f371af1a221d8c9cc19f9fa2c8",
        "crates/vw-agent/src/gateway/api/handlers/session/stream.rs": "ca98b88770df383f3267cdd8c4e91dc4708086c756d28826ceebdeecec56d60e",
        "crates/vw-agent/src/session/processor/mod.rs": "45c71ad9747dda750a3bcf5f3589cfa20c39fb909e64db4448683ae5d3331494",
        "crates/vw-agent/src/agent_apps/mcp/acp_mount.rs": "76de4573bbc80aec1db42ad6bc9518fc3727d7ccc531e883842573ca9e24d1dd",
        "crates/libs/session-engine/src/runner.rs": "6057f76cfbef59f8261b8a66f00adeea3591221c4689aa8f7eae7b44562e0cf2",
    }
}


def round45_turn(source):
    replacements = {
        "timeout=240)": "timeout=660)",
        "deadline = time.monotonic() + 180": "deadline = time.monotonic() + 600",
        "context.check(phase, time.monotonic() < deadline)":
            "context.check(phase, time.monotonic() < (deadline if probe.round45_first_model_at is None else probe.round45_first_model_at + 180))",
    }
    for before, after in replacements.items():
        if source.count(before) != 1:
            raise ValueError("Frozen QEMU turn contract changed")
        source = source.replace(before, after)
    return source


def acceptance_driver_source(source, scope):
    def span(start, end, replacement=""):
        nonlocal source
        if source.count(start) != 1 or source.count(end) != 1:
            raise ValueError("Frozen Auggie driver contract changed")
        first = source.index(start)
        last = source.index(end, first + len(start))
        source = source[:first] + replacement + source[last:]

    # Cold install and native initialize have separate AMD64 receipts.
    span("    with platform_process(", "    service = context.counter_mcp_service()")
    if scope == "review-first":
        span('        second, _ = turn(context, "continuation"',
             "        mounts(context, query, server, target, service, policy, token)",
             '        results["launch"] = {"status": "passed"}\n'
             '        results["session_model"] = {"status": "passed", "upstream": "loopback"}\n')
    return source


def revocation_http_counts(rows):
    return {
        "http_requests_after_revocation": len(rows),
        "get_requests_after_revocation": sum(row["method"] == "GET" for row in rows),
        "post_requests_after_revocation": sum(row["method"] == "POST" for row in rows),
    }


def review_first_passed(report, mcp_traffic, model_traffic, gateway_exits, remaining):
    phases = report.get("phases", {})
    required = ("installation", "launch", "session_model", "mounts", "approval", "cleanup")
    skipped = ("continuation", "cancellation", "recovery")
    counts = report.get("candidate", {}).get("loopback_mcp", {})
    call_ids = counts.get("call_ids", {})
    original_ids = call_ids.get("approved", []) + call_ids.get("rejected", [])
    error = report.get("error", {})
    return (
        error.get("category") == "incomplete_offline_acceptance"
        and error.get("stage") == "report" and error.get("status") == "blocked"
        and all(phases.get(phase, {}).get("status") == "passed" for phase in required)
        and all(phases.get(phase, {}).get("status") == "blocked" for phase in skipped)
        and phases["approval"]["rejections"] > 0 and phases["session_model"]["rejections"] > 0
        and counts.get("transport") == "stdio" and counts.get("source") == "reviewed_counter_service"
        and counts.get("approved") == 1 and counts.get("rejected") == 0
        and len(original_ids) == len(set(original_ids)) == 4
        and mcp_traffic.get("rejection_assertion_returned") is True
        and all(traffic.get("http_requests_after_revocation") == 0
                for traffic in (mcp_traffic, model_traffic))
        and report.get("gateway_cleanup") == "passed" and not remaining
        and bool(gateway_exits)
        and all(child["exit_code"] == 0 and child["still_running"] is False for child in gateway_exits)
    )


def closed_executable(name):
    return name if name in {"shiju", "bwrap", "entry (deleted)", "node", "ld-linux-x86-64.so.2"} else "other"


def bridge_http_status(error):
    match = re.search(r"\bAuggie model request failed \(HTTP ([1-5][0-9]{2})\)", str(error))
    return int(match[1]) if match else None


def review_preflight_error_stage(error):
    markers = {
        "Auggie Linux requires a bound agent profile": "profile_required",
        "Auggie Linux requires an authenticated workspace turn": "turn_context_required",
        "Auggie Linux requires a current project": "project_required",
        "Auggie Linux ACP project does not match the admitted session": "admitted_project_mismatch",
        "Auggie Linux ACP cwd does not match the authenticated workspace": "workspace_mismatch",
        "ACP cwd does not match the host session workspace": "workspace_mismatch",
        "Reviewed MCP session ownership mismatch": "review_owner_mismatch",
        "Reviewed MCP gateway session ownership is unavailable": "review_owner_unavailable",
        "Cannot establish reviewed MCP session ownership": "review_owner_unavailable",
        "Reviewed MCP selection was revoked": "review_revoked",
        "reviewed MCP selection: NotFound": "review_not_found",
        "reviewed MCP selection: PermissionDenied": "review_denied",
        "reviewed MCP selection: StaleRevision": "review_stale",
    }
    return next((stage for marker, stage in markers.items() if marker in str(error)), None)


def mounted_probe_rejection(probe):
    checks = {
        "Auggie mount model changed": "wrong_model_or_stream",
        "Auggie did not preserve the original tool result ID": "tool_result_id_mismatch",
        "Auggie skill read did not return the actual fixture content": "skill_content_mismatch",
        "Auggie read approval result changed": "read_approval_result_mismatch",
        "Auggie did not return the independent MCP execution counter": "counter_result_mismatch",
        "Auggie bypassed the native or selected skill scanner": "skill_discovery_mismatch",
        "Auggie activated a skill before reading it": "skill_preloaded",
        "Auggie exposed an unselected global skill": "unselected_skill_visible",
        "Auggie mount proof was not observed": "fixture_release_timeout",
        "Auggie did not advertise the selected native/managed tool": "tool_not_advertised",
        "invalid Auggie Chat Completions envelope": "invalid_chat_envelope",
    }
    pending_step = probe.pending.get("step") if probe.pending is not None else None
    known_steps = {"native", "native_read", "selected", "selected_read", "read_probe", "execution_count"}
    return {
        "expected_review": "denied" if probe.rejected else "approved",
        "pending_step": pending_step if pending_step in known_steps else None,
        "fixture_check": checks.get(probe.failure, "unclassified_fixture_failure"),
    }


def enable_relay_warnings(env):
    env["RUST_LOG"] = ("vw_acp::protocol_boundary=debug,vw_agent::model_relay::transport=warn,"
                       "acp_model_relay_diagnostic=debug")


def relay_warning_observations(text):
    markers = {
        "OpenAI relay credential resolution failed": "credential",
        "OpenAI relay bound model validation failed": "bound_model",
    }
    observations = []
    for raw in text.splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m", "", raw)
        status = re.search(r'\bstatus"?\s*[:=]\s*([1-5][0-9]{2})\b', line)
        if status:
            for marker, stage in markers.items():
                if marker in line:
                    observations.append({"stage": stage, "status": int(status[1])})
                    break
        if len(observations) == 128:
            break
    return {"attribution": "observed" if observations else "unknown", "events": observations}


def relay_diagnostic_observations(text):
    phases = {"launch", "request", "before_credential", "after_credential"}
    reasons = {"request_model", "relay_identity", "ingress_protocol", "tenant_mismatch",
               "project_mismatch", "catalog_read", "provider_missing", "model_unavailable",
               "model_snapshot", "credential", "bound_transport", "upstream_target",
               "send_rejected", "upstream_http"}
    observations = []
    for raw in text.splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m", "", raw)
        if "acp_model_relay_diagnostic" not in line or "ACP model relay rejection" not in line:
            continue
        phase = re.search(r'\bphase"?\s*[:=]\s*"?([a-z_]+)', line)
        reason = re.search(r'\breason"?\s*[:=]\s*"?([a-z_]+)', line)
        status = re.search(r'\bstatus"?\s*[:=]\s*([45][0-9]{2})\b', line)
        if phase and reason and status and phase[1] in phases and reason[1] in reasons:
            observations.append({"phase": phase[1], "reason": reason[1], "status": int(status[1])})
        if len(observations) == 128:
            break
    return {"attribution": "observed" if observations else "unknown", "events": observations}


class PassiveModelTimeline:
    """Observe existing authenticated HTTP calls; never query or renew a catalog."""

    def __init__(self, started):
        self.started = started
        self.events = []
        self.last_catalog = None
        self.last_successful_catalog = None
        self.first_successful_catalog = None
        self.first_inference_seen = False
        self.lock = threading.Lock()

    def request(self, method, path, authenticated, stage, now):
        if not authenticated or (method, path) not in {
            ("GET", "/v1/models"), ("POST", "/v1/chat/completions")
        }:
            return None
        stages = {"selection", "first_turn", "continuation", "cancellation", "recovery",
                  "mounts_selection", "mounts", "review_revocation", "model_revocation"}
        with self.lock:
            gap = lambda previous: None if previous is None else round(now - previous, 3)
            row = {"ordinal": len(self.events) + 1,
                   "kind": "models_get" if method == "GET" else "inference_post",
                   "stage": stage if stage in stages else "unknown",
                   "elapsed_seconds": round(now - self.started, 3),
                   "seconds_since_previous_authenticated_models_get": gap(self.last_catalog),
                   "seconds_since_previous_successful_models_get": gap(self.last_successful_catalog),
                   "seconds_since_first_successful_models_get": gap(self.first_successful_catalog),
                   "first_inference_post": method == "POST" and not self.first_inference_seen}
            self.events.append(row)
            if method == "GET":
                self.last_catalog = now
            else:
                self.first_inference_seen = True
            return row

    def response(self, row, status, completed):
        if row is None:
            return
        with self.lock:
            row["http_status"] = status if isinstance(status, int) and 100 <= status <= 599 else None
            row["response_completed"] = completed is True
            successful = completed is True and row["http_status"] is not None and 200 <= status < 300
            row["successful_http_response"] = successful
            gap = row["seconds_since_previous_successful_models_get"]
            row["successful_http_response_with_catalog_gap_over_300_seconds"] = (
                successful and gap is not None and gap > 300)
            if row["kind"] == "models_get" and successful:
                at = self.started + row["elapsed_seconds"]
                self.last_successful_catalog = at if self.last_successful_catalog is None else max(at, self.last_successful_catalog)
                self.first_successful_catalog = at if self.first_successful_catalog is None else min(at, self.first_successful_catalog)

    def snapshot(self):
        with self.lock:
            return {"scope": "passive_authenticated_http_metadata", "events": [dict(row) for row in self.events]}


def process_snapshot(proc, owner, runner):
    if not owner:
        return []
    rows = []
    for path in proc.iterdir():
        if not path.name.isdigit():
            continue
        try:
            pid = int(path.name)
            identity = runner.linux_process_stat(proc, pid)
            if pid == owner["pid"]:
                if identity != owner:
                    continue
            else:
                runner.linux_descendant_chain(proc, pid, owner)
            status = dict(line.split(":", 1) for line in (path / "status").read_text().splitlines() if ":" in line)
            rows.append({"pid": pid, "state": status.get("State", "").split()[0],
                         "executable": closed_executable((path / "exe").readlink().name),
                         "NoNewPrivs": status.get("NoNewPrivs", "").strip(),
                         "Seccomp": status.get("Seccomp", "").strip(),
                         "Seccomp_filters": status.get("Seccomp_filters", "").strip()})
        except (OSError, ValueError, IndexError):
            continue
    return rows


def remaining_owned_processes(proc, binaries, identities, runner):
    """Check both observed process identities and the exact delivered binaries."""
    expected_executables = {binaries / role for role in BINARY_ROLES}
    remaining = set()
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        try:
            identity = runner.linux_process_stat(proc, pid)
            if (pid, identity["start"]) in identities:
                remaining.add(pid)
            elif (entry / "exe").readlink() in expected_executables:
                remaining.add(pid)
        except (OSError, ValueError, IndexError):
            continue
    return sorted(remaining)


def gateway_load_sample(proc, pid, expected_start=None, *, include_io=False):
    process = proc / str(pid)
    try:
        fields = (process / "stat").read_text().rpartition(")")[2].split()
        ticks = os.sysconf("SC_CLK_TCK")
        start = int(fields[19])
        if expected_start is not None and start != expected_start:
            return None
        uptime = float((proc / "uptime").read_text().split()[0])
        sample = {"pid": pid, "start": start, "elapsed_seconds": round(uptime - start / ticks, 3),
                  "cpu_seconds": round((int(fields[11]) + int(fields[12])) / ticks, 3)}
    except (OSError, ValueError, IndexError):
        return None

    if include_io:
        sample["io"] = None
        try:
            counters = (line.split(":", 1) for line in (process / "io").read_text().splitlines() if ":" in line)
            sample["io"] = {key: int(value) for key, value in counters
                            if key in {"rchar", "wchar", "read_bytes", "write_bytes"}}
            current_start = int((process / "stat").read_text().rpartition(")")[2].split()[19])
            if current_start != start:
                return None
        except (OSError, ValueError, IndexError):
            sample["io"] = None
    return sample


def record_gateway_cpu(samples, last_seen, current):
    identity = current["pid"], current["start"]
    elapsed = current["elapsed_seconds"]
    if identity in last_seen and elapsed - last_seen[identity] < 5:
        return False
    last_seen[identity] = elapsed
    samples.append(current)
    return True


def verify_inputs(args):
    if (len(args.binary_sha256) != 3
            or any(not re.fullmatch(r"[0-9a-f]{64}", digest) for digest in args.binary_sha256)):
        raise ValueError("Three reviewed delivery SHA-256 values are required")
    if args.source_commit not in REVIEW_SOURCE_SHA256:
        raise ValueError("Unreviewed source delivery")
    pinned_sources = SOURCE_SHA256 | REVIEW_SOURCE_SHA256[args.source_commit]
    for directory, files in ((args.source, pinned_sources),
                             (args.binaries, dict(zip(BINARY_ROLES, args.binary_sha256)))):
        for name, expected in files.items():
            actual = hashlib.sha256((directory / name).read_bytes()).hexdigest()
            if actual != expected:
                raise ValueError("Round 53 frozen input digest mismatch")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "binaries", "candidate", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--binary-sha256", nargs=3, required=True,
                        metavar=("SHIJU_SHA", "ACP_SHA", "AIONRS_SHA"),
                        help="Exact delivery manifest digests, in shiju/acp/aionrs-acp order")
    parser.add_argument("--source-commit", choices=REVIEW_SOURCE_SHA256, required=True)
    parser.add_argument("--scope", choices=("review-first", "full"), default="full",
                        help="Validate both zero-HTTP revocations first, or run the full regression")
    args = parser.parse_args()
    verify_inputs(args)
    return run(args)


def run(args):
    from pathlib import Path
    import sys,os,json,shutil,threading,time
    sys.dont_write_bytecode=True
    source=args.source.resolve()
    sys.path.insert(0,str(source/'scripts'))
    import verify_acp_linux_backend as runner
    out=args.output.resolve()
    out.mkdir(mode=0o700,exist_ok=True)
    assert out.stat().st_uid==os.getuid() and out.stat().st_mode&0o7777==0o700
    assert not list(out.glob("production-53*")), "Round 53 output already exists"
    original=runner.environment
    observed=[]
    active_context=[]
    run_began=time.monotonic()
    model_traffic=[]
    traffic_lock=threading.Lock()
    def traffic_checkpoint():
     with traffic_lock:
      return len(model_traffic)
    def traffic_since(checkpoint):
     with traffic_lock:
      return revocation_http_counts(model_traffic[checkpoint:])
    model_timeline=PassiveModelTimeline(run_began)
    traffic_stage={"value":"selection"}
    timeline_file_lock=threading.Lock()
    def save_model_timeline():
     with timeline_file_lock:
      (out/'production-53-model-timeline.json').write_text(json.dumps(model_timeline.snapshot(),indent=2)+'\n')
    model_revocation_checkpoint=None
    def environment(root):
     env=original(root)
     runtime_parent=Path(env['VIBEWINDOW_CONFIG_DIR'])/'acp-runtime'
     runtime_parent.mkdir(mode=0o700)
     def watch():
      import re
      cpu_samples=[]
      last_gateway_sample={}
      while root.exists():
       boundaries=[]
       relay_warnings=[]
       relay_diagnostics=[]
       cpu_changed=False
       for proc in Path('/proc').iterdir():
        if not proc.name.isdigit():continue
        try:
         env=dict(x.split(b'=',1) for x in (proc/'environ').read_bytes().split(b'\0') if b'=' in x)
         args=(proc/'cmdline').read_bytes().split(b'\0')
         if env.get(b'VIBEWINDOW_CONFIG_DIR')!=str(root/'config').encode() or b'gateway' not in args:continue
         sample=gateway_load_sample(Path('/proc'),int(proc.name))
         if sample is not None and record_gateway_cpu(cpu_samples,last_gateway_sample,sample):
          cpu_changed=True
        except (OSError,ValueError):pass
       if cpu_changed:
        (out/'production-53-cpu.json').write_text(json.dumps(cpu_samples,indent=2)+'\n')
       modes=[]
       for pattern,role in [('config/acp-auggie-state/*','history_root'),('config/acp-auggie-state/*/checkpoint','checkpoint'),('tmp/shiju-acp-launch-*/linux/state/history','staged_history')]:
        for path in root.glob(pattern):
         try:
          st=path.stat();modes.append({'role':role,'mode':oct(st.st_mode&0o7777),'uid':st.st_uid,'dirty':(path/'DIRTY').exists(),'entries':len(list(path.iterdir()))})
         except OSError:pass
       if modes:
        log=out/'production-53-directory-health.json';old=json.loads(log.read_text()) if log.exists() else []
        for row in modes:
         if row not in old:old.append(row)
        log.write_text(json.dumps(old,indent=2)+'\n')
       for p in root.rglob('debug.log'):
        try:
         text=p.read_text(errors='replace')
         relay_warnings.extend(relay_warning_observations(text)['events'])
         relay_diagnostics.extend(relay_diagnostic_observations(text)['events'])
         for line in text.splitlines():
          if 'ACP protocol boundary' not in line:continue
          line=re.sub(r'\x1b\[[0-9;]*m','',line)
          direction=re.search(r'direction[= ]+(Inbound|Outbound)',line)
          stage=re.search(r'stage[= ]+"?([a-z_]+)',line)
          if direction and stage:boundaries.append({'direction':direction[1],'stage':stage[1]})
        except OSError:pass
       if boundaries:(out/'production-53-protocol-edges.json').write_text(json.dumps(boundaries,indent=2)+'\n')
       (out/'production-53-relay-rejections.json').write_text(json.dumps({'attribution':'observed' if relay_warnings else 'unknown','events':relay_warnings[:128]},indent=2)+'\n')
       (out/'production-53-relay-diagnostics.json').write_text(json.dumps({'attribution':'observed' if relay_diagnostics else 'unknown','events':relay_diagnostics[:128]},indent=2)+'\n')
       time.sleep(1)
     threading.Thread(target=watch,daemon=True).start()
     return env
    def classify_error(error):
     preflight_stage=review_preflight_error_stage(error)
     if preflight_stage is not None:return preflight_stage
     text=str(error)
     if text=='cancelled':return 'cancelled'
     bridge_markers=['incomplete tool results','unmatched tool result','unsupported tool result content','unsupported request content','duplicate tool ID','unsupported response content','selected model mismatch','unsupported system prompt replacements','invalid model stream','model stream failed','truncated model stream','unsupported model stop reason','inconsistent tool completion','invalid returned tool','read is outside the approved roots','model request failed']
     for marker in bridge_markers:
      if 'Auggie '+marker in text:return 'bridge_'+marker.replace(' ','_')
     for marker in ['No response','empty response','Empty response','Cancelled','cancelled','end_turn','refusal','max_tokens','stop sequence','No content','no content','prompt failed','Prompt failed']:
      if marker in text:return 'known_'+marker.lower().replace(' ','_')
     for marker,tag in [('Auggie history has an incomplete stop/checkpoint','dirty_history'),('Auggie history/stage directory must be private and owned','history_mode'),('Auggie launch directory owner is gone','directory_owner_gone'),('Invalid Linux Auggie staging or launch scope','invalid_launch_scope'),('Could not restore ACP session','native_restore_failed'),('Auggie launch was revoked','binding_revoked'),('Reviewed ACP MCP selection was revoked','mcp_review_revoked')]:
      if marker in text:return tag
     return 'unclassified_runtime_error'
    import subprocess
    real_popen=subprocess.Popen;gateway_children=[]
    def captured_popen(argv,*args,**kwargs):
     child=real_popen(argv,*args,**kwargs)
     if isinstance(argv,list) and len(argv)>1 and argv[1]=='gateway':gateway_children.append(child)
     return child
    subprocess.Popen=captured_popen
    import inspect
    from contextlib import contextmanager
    import verify_acp_approval as approval_module
    original_gateway=runner.gateway
    health_gateway=original_gateway
    @contextmanager
    def captured_gateway(*args,**kwargs):
     try:
      with health_gateway(*args,ready_timeout=180,**kwargs) as url:yield url
     except BaseException as error:
      known={literal:literal in str(error) for literal in ['did not become ready','exited during startup','did not shut down on interrupt','leaked owned processes']}
      (out/'production-53-gateway-boundary-error.json').write_text(json.dumps({'type':type(error).__name__,'known':known})+'\n')
      raise
     finally:
      (out/'production-53-gateway-exits.json').write_text(json.dumps([{'exit_code':child.poll(),'still_running':child.poll() is None} for child in gateway_children],indent=2)+'\n')
    runner.gateway=captured_gateway
    original_request=runner.Context.request
    original_start=runner.Context.start_gateway
    def start_gateway(self):
     # The frozen driver sets its protocol filter before each model gateway.
     # Add only the closed relay diagnostic and existing status-only warn targets.
     enable_relay_warnings(self.env)
     return original_start(self)
    runner.Context.start_gateway=start_gateway
    original_remember=runner.Context._remember_gateway
    original_close=runner.Context.close_gateway
    process_events=[];stream_events=[];api_events=[]
    selection_load=[]
    api_lock=threading.Lock()
    def emit_api(row):
     with api_lock:
      api_events.append(row)
      (out/'production-53-api-events.json').write_text(json.dumps(api_events,indent=2)+'\n')
    def request(self,phase,route,*args,**options):
     nonlocal model_revocation_checkpoint
     if options.get('method')=='DELETE' and route.startswith('/provider/connections/'):
      model_revocation_checkpoint=traffic_checkpoint()
      traffic_stage['value']='model_revocation'
     began=time.monotonic()
     path=route.split('?',1)[0]
     kind='defaults' if path=='/global/config/acp/defaults' else 'config' if path=='/global/config' else 'provider_connection' if path.startswith('/provider/connections') else 'capability' if path=='/acp-model-source/auggie' else 'model_selection' if path.startswith('/session/') and path.endswith('/acp-model-source') else 'chat' if path=='/chat/stream' else 'stop' if path.startswith('/chat/stream/') and path.endswith('/stop') else 'session' if path=='/session' else 'other'
     gateway=self._gateway_identity if kind=='model_selection' else None
     before=(gateway_load_sample(Path('/proc'),gateway['pid'],gateway['start'],include_io=True)
             if gateway is not None else None)
     if kind in ('session','model_selection'):traffic_stage['value']='mounts_selection' if phase in ('mounts','approval') else 'selection'
     emit_api({'phase':phase,'kind':kind,'state':'started'})
     try:result=original_request(self,phase,route,*args,**options)
     except Exception as error:
      import traceback
      row={'phase':phase,'kind':kind,'elapsed_seconds':round(time.monotonic()-began,3),'type':type(error).__name__,'http_status':getattr(error,'status',None) if isinstance(getattr(error,'status',None),int) else None,'missing_auggie_key':isinstance(error,KeyError) and error.args==('auggie',),'frames':[{'function':f.name,'file':Path(f.filename).name,'line':f.lineno} for f in traceback.extract_tb(error.__traceback__)]}
      emit_api({'phase':phase,'kind':kind,'state':'failed','elapsed_seconds':row['elapsed_seconds'],'type':row['type']})
      with api_lock:
       if not (out/'production-53-api-failure.json').exists():(out/'production-53-api-failure.json').write_text(json.dumps(row,indent=2)+'\n')
      raise
     finally:
      if gateway is not None:
       after=gateway_load_sample(Path('/proc'),gateway['pid'],gateway['start'],include_io=True)
       row={'phase':phase,'request_elapsed_seconds':round(time.monotonic()-began,3),
            'gateway_before':before,'gateway_after':after}
       with api_lock:
        selection_load.append(row)
        try:
         (out/'production-53-model-selection-load.json').write_text(json.dumps(selection_load,indent=2)+'\n')
        except OSError:
         pass
      if phase=='session_model' and route.startswith('/chat/stream') and '/stop' not in route and model_revocation_checkpoint is not None:
       traffic=traffic_since(model_revocation_checkpoint)
       (out/'production-53-model-revocation-traffic.json').write_text(json.dumps(traffic)+'\n')
       error=sys.exc_info()[1]
       if error is None or isinstance(error, approval_module.GatewayError) and error.status in (400,401,403):
        self.check('session_model',traffic['http_requests_after_revocation']==0)
     row={'phase':phase,'kind':kind,'state':'returned','elapsed_seconds':round(time.monotonic()-began,3)}
     if kind=='stop':row['cancelled']=json.loads(result).get('cancelled') is True
     emit_api(row)
     if route.startswith('/chat/stream') and '/stop' not in route:
      from acp_skill_coexistence.auggie_linux_acceptance import events
      rows=events(result)
      stream_events.append({'phase':phase,'types':[x.get('type') for x in rows],'errors':[classify_error(x.get('error')) for x in rows if x.get('type')=='chat.error'],'model_http_statuses':[bridge_http_status(x.get('error')) for x in rows if x.get('type')=='chat.error']})
      (out/'production-53-stream-events.json').write_text(json.dumps(stream_events,indent=2)+'\n')
     return result
    def remember(self,pid):
     original_remember(self,pid)
     owner=self._gateway_identity.copy()
     self._round45_owner=owner
     def watch():
      seen=set()
      while self._gateway_sid==pid:
       for path in Path('/proc').iterdir():
        if not path.name.isdigit():continue
        try:
         identity=runner.linux_process_stat(Path('/proc'),int(path.name))
         if int(path.name)!=owner['pid']:runner.linux_descendant_chain(Path('/proc'),int(path.name),owner)
         status=dict(line.split(':',1) for line in (path/'status').read_text().splitlines() if ':' in line)
         exe=os.readlink(path/'exe');row={'pid':int(path.name),'start':identity['start'],'state':status.get('State','').split()[0],'executable':closed_executable(Path(exe).name),'NoNewPrivs':status.get('NoNewPrivs','').strip(),'Seccomp':status.get('Seccomp','').strip(),'Seccomp_filters':status.get('Seccomp_filters','').strip()}
         if row['executable']=='entry (deleted)':
          import fcntl,array,termios
          queues={}
          for number in [0,1]:
           fd=os.open(path/'fd'/str(number),os.O_RDONLY|os.O_NONBLOCK|os.O_CLOEXEC)
           try:
            count=array.array('i',[0]);fcntl.ioctl(fd,termios.FIONREAD,count,True)
            queues[str(number)]={'queued_bytes':count[0],'flags':next(x.split(':',1)[1].strip() for x in (path/'fdinfo'/str(number)).read_text().splitlines() if x.startswith('flags:'))}
           finally:os.close(fd)
          row['queues']=queues
          row['wait_channel']=(path/'wchan').read_text().strip()
         key=json.dumps(row,sort_keys=True)
         if key not in seen:seen.add(key);process_events.append(row)
        except (OSError,ValueError,IndexError):pass
       (out/'production-53-process-events.json').write_text(json.dumps(process_events,indent=2)+'\n')
       time.sleep(1)
     threading.Thread(target=watch,daemon=True).start()
    runner.Context.request=request
    runner.Context._remember_gateway=remember
    import inspect,hashlib
    original_load=runner.load_driver
    def extended_driver(agent):
     run,digest=original_load(agent);module=sys.modules[run.__module__]
     text=round45_turn(inspect.getsource(module.turn))
     (out/'production-53-extended-turn.py').write_text(text)
     exec(compile(text,'auggie-round45-startup-only','exec'),module.__dict__)
     def reviewed_preseed(context,manifest):
      runtime=Path(context.env['VIBEWINDOW_CONFIG_DIR'])/'acp-runtime/auggie-0.37.1-linux-x64-unix-v1'
      runtime.parent.mkdir(mode=0o700,exist_ok=True)
      st=runtime.parent.stat()
      context.check('installation',st.st_uid==os.getuid() and st.st_mode&0o7777==0o700)
      shutil.copytree(args.candidate.resolve(),runtime)
      target=manifest['targets']['x64']
      context.check('installation',len(target['files'])==37)
      context.discover_candidate(runtime/'auggie',runtime/'node',arguments=('--acp',))
      context.record_artifact_files(runtime,target['files'])
      module.verify_elf(runtime/'node',context.architecture)
      context.check('installation',module.sha256(runtime/'node')==target['node']['entry_sha256'])
      return runtime,target
     module.install_runtime=reviewed_preseed
     derived=acceptance_driver_source(inspect.getsource(run),args.scope)
     exec(compile(derived,'auggie-preseeded-full-model-and-mcp','exec'),module.__dict__)
     run=module.run
     digest=hashlib.sha256((derived+Path(__file__).read_text()).encode()).hexdigest()
     original_handler=runner.CounterMcpService.handler
     first_mount_rejections={}
     mount_rejections_lock=threading.Lock()
     def counted_handler(service,base):
      parent=original_handler(service,base)
      class ObservedHandler(parent):
       def send_response(self,status,message=None):
        self._observed_http_status=status
        return super().send_response(status,message)
       def count(self,method):
        self._timeline_row=model_timeline.request(method,self.path,self.headers.get('Authorization')=='Bearer '+self.server.key,traffic_stage['value'],time.monotonic())
        save_model_timeline()
        with traffic_lock:
         model_traffic.append({'ordinal':len(model_traffic)+1,'method':method,'authenticated':self.headers.get('Authorization')=='Bearer '+self.server.key,'phase':getattr(self.server.probe,'observed_phase','unknown')})
         (out/'production-53-model-http-counts.json').write_text(json.dumps(model_traffic,indent=2)+'\n')
        if method=='POST' and self.headers.get('Authorization')=='Bearer '+self.server.key:
         if getattr(self.server.probe,'round45_first_model_at',None) is None:self.server.probe.round45_first_model_at=time.monotonic()
         owner=getattr(active_context[0],'_round45_owner',None) if active_context else None
         snapshots=process_snapshot(Path('/proc'),owner,runner)
         (out/'production-53-first-model-process.json').write_text(json.dumps({'elapsed_seconds':round(time.monotonic()-run_began,3),'turn_elapsed_seconds':round(time.monotonic()-getattr(self.server.probe,'round45_started_at',run_began),3),'processes':snapshots},indent=2)+'\n') if not (out/'production-53-first-model-process.json').exists() else None
       def observed_http(self,method):
        probe=self.server.probe
        self._observed_http_status=None
        self.count(method);completed=False
        try:
         result=super().do_POST() if method=='POST' else super().do_GET();completed=True;return result
        finally:
         model_timeline.response(self._timeline_row,self._observed_http_status,completed)
         save_model_timeline()
         if method=='POST' and self._observed_http_status==422 and isinstance(probe,module.MountedProbe):
          rejection=mounted_probe_rejection(probe)
          review=rejection['expected_review']
          with mount_rejections_lock:
           if review not in first_mount_rejections:
            first_mount_rejections[review]=rejection
            (out/'production-53-first-mount-rejections.json').write_text(json.dumps(first_mount_rejections,indent=2)+'\n')
       def do_POST(self):return self.observed_http('POST')
       def do_GET(self):return self.observed_http('GET')
      return ObservedHandler
     runner.CounterMcpService.handler=counted_handler
     original_revoke=module.reject_revoked_mcp
     def observed_revoke(context,query,session,server):
      before=traffic_checkpoint();returned=False
      traffic_stage['value']='review_revocation'
      try:
       result=original_revoke(context,query,session,server);returned=True;return result
      finally:
       traffic=traffic_since(before)
       traffic['rejection_assertion_returned']=returned
       (out/'production-53-mcp-revocation-traffic.json').write_text(json.dumps(traffic)+'\n')
       if returned:context.check('approval',traffic['http_requests_after_revocation']==0)
     module.reject_revoked_mcp=observed_revoke
     original_response=module.ChatProbe.response;model_observations=[]
     def observed_response(self,body):
      import collections
      previous=list(self.previous)
      entry={'phase':getattr(self,'observed_phase','unknown'),'roles':dict(collections.Counter(row.get('role','unknown') for row in body.get('messages',[]))),'previous_assistant_present':[any(row.get('role')=='assistant' and value in json.dumps(row.get('content')) for row in body.get('messages',[])) for value in previous],'previous_any_role_present':[any(value in json.dumps(row.get('content')) for row in body.get('messages',[])) for value in previous]}
      try:return original_response(self,body)
      except Exception as error:
       known={'Auggie continuation lost prior reply':'prior_reply_missing','Auggie fixture did not release the live supplier observation':'fixture_release_timeout','Auggie selected model or streaming protocol changed':'wrong_model_or_stream','Auggie loopback request bypassed the supplier\'s native read tool':'native_view_missing'}
       entry['failure']=known.get(str(error),'unclassified_fixture_failure');raise
      finally:
       model_observations.append(entry);(out/'production-53-model-observations.json').write_text(json.dumps(model_observations,indent=2)+'\n')
     module.ChatProbe.response=observed_response
     original_turn=module.turn;timings=[]
     def timed_turn(context,phase,*args,**options):
      began=time.monotonic();row={'phase':phase,'started':True,'cancel_requested':options.get('cancel',False)}
      traffic_stage['value']='first_turn' if phase=='session_model' else 'mounts' if phase in ('mounts','approval') else phase
      probe=options.get('probe') or module.ChatProbe(args[4] if len(args)>4 else options.get('previous',()))
      probe.observed_phase=phase;probe.round45_started_at=began;probe.round45_first_model_at=None;options['probe']=probe
      try:
       result=original_turn(context,phase,*args,**options);row['returned']=True;return result
      finally:
       row['elapsed_seconds']=round(time.monotonic()-began,3);timings.append(row)
       if row['cancel_requested']:(out/'production-53-cancellation-outcome.json').write_text(json.dumps(row,indent=2)+'\n')
       (out/'production-53-stage-timings.json').write_text(json.dumps(timings,indent=2)+'\n')
     module.turn=timed_turn
     def observed_driver(context):
      active_context.append(context)
      try:return run(context)
      except BaseException as error:
       import traceback
       row={'type':type(error).__name__,'http_status':getattr(error,'status',None) if isinstance(getattr(error,'status',None),int) else None,'missing_auggie_key':isinstance(error,KeyError) and error.args==('auggie',),'frames':[{'function':f.name,'file':Path(f.filename).name,'line':f.lineno} for f in traceback.extract_tb(error.__traceback__)]}
       (out/'production-53-driver-failure.json').write_text(json.dumps(row,indent=2)+'\n')
       raise
     return observed_driver,digest
    runner.load_driver=extended_driver
    (out/'production-53-scope.json').write_text(json.dumps({'formal_gateway':True,'full_driver':args.scope=='full','acceptance_scope':args.scope,'runtime_preseeded':True,'cold_install_repeated':False,'native_initialize_repeated':False,'cold_install_evidence':'production-41/164831bcf17172c78591e72966876e83efa36f10','observation_instrumentation_only':True,'harness_overlay':'ccd2fd03f164b734d3264d7f961bf528df1793e4','health_wait_seconds':180,'strict_candidate_required':True,'delivery_binary_sha256':dict(zip(BINARY_ROLES,args.binary_sha256)),'binary_source':args.source_commit,'fixture_source':args.source_commit,'umask_override':False,'mount_wrapper':False,'model_observation_seconds':600,'stream_transport_seconds':660,'post_first_model_observation_seconds':180,'stop_response_seconds':15,'released_model_response_seconds':30,'round':53,'startup_reason':'QEMU round44 reached selection but no first model POST within 180 seconds; 600 applies only before the first authenticated model POST; later tool observation stays 180 seconds','history_policy_unchanged':True,'catalog_timing':'passive authenticated models GET and inference POST only; no renewal requests or forced delay'})+'\n')
    runner.environment=environment
    sys.argv=[str(source/'scripts/verify_acp_linux_backend.py'),'--agent','auggie','--offline-only','--require-candidate-evidence','--environment-kind','system_emulation','--timeout','3600','--output',str(out/'production-53.json')]
    for role,name in [('gateway','shiju'),('acp','acp'),('aionrs','aionrs-acp')]:sys.argv+=['--'+role+'-bin',str(args.binaries.resolve()/name)]
    code=runner.main()
    release_snapshot=process_snapshot(Path('/proc'),getattr(active_context[0],'_round45_owner',None),runner) if active_context else []
    (out/'production-53-final-processes.json').write_text(json.dumps(release_snapshot,indent=2)+'\n')
    observed_identities={(row['pid'],row['start']) for row in process_events}
    remaining=remaining_owned_processes(Path('/proc'),args.binaries.resolve(),observed_identities,runner)
    (out/'production-53-independent-cleanup.json').write_text(json.dumps({
        'remaining_owned_pids':remaining, 'owned_processes_exited':not remaining},indent=2)+'\n')
    if args.scope=='review-first':
     def receipt(suffix):
      path=out/('production-53'+suffix+'.json')
      return json.loads(path.read_text()) if path.exists() else {}
     accepted=review_first_passed(receipt(''),receipt('-mcp-revocation-traffic'),
                                  receipt('-model-revocation-traffic'),
                                  receipt('-gateway-exits'),remaining or release_snapshot)
     (out/'production-53-review-first-result.json').write_text(json.dumps({
        'passed':accepted,'standard_report_exit_code':code,'full_acceptance_run':False},indent=2)+'\n')
     return 0 if accepted else code or 1
    if remaining or release_snapshot:
     return code or 1
    return code


if __name__ == "__main__":
    raise SystemExit(main())
