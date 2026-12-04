#!/usr/bin/env python3
"""Prepare or test an architecture-specific siGit v7 approval in an isolated gateway build."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import secrets
import shutil
import tempfile
import time
from urllib.parse import urlencode

from acp_skill_coexistence import sigit
from verify_acp_approval import GatewayError, environment, gateway, request
from verify_acp_integration import require
from verify_acp_linux_backend import (
    linux_descendant_chain, linux_executable_mapping, linux_isolation,
    linux_process_stat, sha256, verify_binary,
)
from verify_acp_skill_coexistence import model_server
from verify_sigit_linux_readonly_candidate import (
    INTERPRETERS, Turn, candidate_status, host_architecture, inspect_artifact,
)

RECIPE = Path("patches/acp-model-source/sigit/linux-readonly.json")
EVIDENCE = sigit.ROOT / "docs/dev/acp/mcp-acceptance/linux"
PEER_TABLES = (RECIPE.with_name("linux-unix-mcp-reviewed.json"),
               RECIPE.with_name("linux-skill-snapshot-reviewed.json"))
INSTALL = "/desktop/acp-install/sigit"
INSTALLED = "/global/config/acp/installed"
DEFAULTS = "/global/config/acp/defaults"
PROFILE = "acp-sigit"
PROVIDER = "sigit-readonly-experiment"
MODEL_ID = f"{PROVIDER}/{sigit.MODEL}"


def review_inputs(approval_file=None, receipt_file=None):
    require((approval_file is None) == (receipt_file is None),
            "provide both siGit v7 approval and native isolation receipt")
    recipe = json.loads((sigit.ROOT / RECIPE).read_text())
    approval_file = approval_file or EVIDENCE / "sigit-arm64-v7-experiment.json"
    receipt_file = receipt_file or EVIDENCE / "sigit-arm64-v7-native.json"
    approval = json.loads(approval_file.read_text())
    receipt = json.loads(receipt_file.read_text())
    review = approval["reviewed_runtime"]
    runtime = review["runtime"]
    arch = receipt.get("architecture")
    target = f"{arch}-unknown-linux-gnu"
    require(approval["experimental_only"] is True
            and review["isolation_receipt_sha256"] == sha256(receipt_file)
            and arch in INTERPRETERS and target in recipe["targets"]
            and receipt.get("elf_machine") == recipe["targets"][target]
            and receipt.get("elf_interpreter") == INTERPRETERS[arch]
            and receipt.get("candidate_only") is True and receipt["formal_gateway"] is False
            and approval["source_tree_sha256"] == receipt["source_tree_sha256"]
            == recipe["prepared_tree_sha256"]
            and runtime["revision"] == recipe["revision"] and runtime["version"] == recipe["version"]
            and runtime["target"] == target and runtime["entry"] == "package/sigit"
            and runtime["args"] == ["--acp"] and runtime.get("native") is None,
            "siGit experiment does not match the independent v7 target review")
    verify_files(receipt, runtime)
    return recipe, review


def verify_files(report, runtime, *, expected_files=8):
    require((expected_files is None or len(report["files"]) == expected_files) and {
        name: {key: value[key] for key in ("sha256", "executable")}
        for name, value in report["files"].items()
    } == runtime["files"], "siGit artifact files differ from the independent review")


def prepare(checkout, approval_file=None, receipt_file=None):
    require(checkout.resolve(strict=True) == checkout and checkout != sigit.ROOT
            and not (checkout / ".git").exists(), "use a separate git archive checkout")
    recipe, review = review_inputs(approval_file, receipt_file)
    manifest = checkout / RECIPE
    require(manifest.resolve(strict=True) == manifest
            and json.loads(manifest.read_text()) == recipe and recipe["reviewed_runtimes"] == {},
            "checkout must carry the unchanged production recipe")
    target = review["runtime"]["target"]
    for relative in PEER_TABLES:
        peer = checkout / relative
        # Historical ARM64 archives predate the independent v6 tables.
        if not os.path.lexists(peer) and target == "aarch64-unknown-linux-gnu":
            continue
        require(peer.is_file() and peer.resolve(strict=True) == peer
                and target not in json.loads(peer.read_text())["reviewed_runtimes"],
                "v7 requires both peer siGit approvals to be absent on the reviewed target")
    recipe["reviewed_runtimes"][target] = review
    manifest.write_text(json.dumps(recipe, indent=2) + "\n")
    print(sha256(manifest))


def get(url, route, body=None, *, method=None, timeout=60):
    return json.loads(request(url, route, body, method, timeout=timeout))


def check_installation(url, root, candidate, runtime, *, unix_mcp=False, skill_snapshot=False):
    installed = root / runtime["revision"]
    offered = root / "candidates" / runtime["revision"]
    require(not root.exists() and get(url, INSTALL)["supported"] is True
            and get(url, INSTALLED)["sigit"] is False, "expected an approved, cold siGit gateway")

    def install(success):
        report = get(url, INSTALL + "?report=true", {}, method="POST", timeout=180)
        require(report["success"] is success, "unexpected siGit install outcome")
        return report["message"]

    install(False)
    require(not installed.exists(), "failed install published a runtime")
    offered.parent.mkdir(mode=0o700, parents=True)
    shutil.copytree(candidate, offered)
    notice = offered / "NOTICE"
    original = notice.read_bytes()
    notice.write_bytes(original + b"tampered")
    require("checksum mismatch" in install(False), "modified siGit notice was not rejected")
    notice.unlink()
    notice.symlink_to(candidate / "NOTICE")
    require("missing or redirected" in install(False), "linked siGit notice was not rejected")
    require(get(url, INSTALLED)["sigit"] is False and not installed.exists(),
            "invalid runtime became discoverable")
    notice.unlink()
    notice.write_bytes(original)
    notice.chmod(0o600)
    install(True)
    inode = installed.stat().st_ino
    install(True)
    spec = get(url, DEFAULTS)["sigit"]
    require(get(url, INSTALLED)["sigit"] is True and not offered.exists()
            and installed.stat().st_ino == inode and Path(spec["command"]) == installed / runtime["entry"]
            and spec.get("args") == runtime["args"] and not spec.get("env"),
            "siGit installation and rediscovery disagree")
    architecture = runtime["target"].removesuffix("-unknown-linux-gnu")
    verify_files(inspect_artifact(installed, architecture, unix_mcp=unix_mcp,
                                 skill_snapshot=skill_snapshot), runtime,
                 expected_files=None if unix_mcp or skill_snapshot else 8)


class ModelHandler(sigit.Handler):
    def do_GET(self):
        self.server.requests["get"] += 1
        if self.path != "/v1/models" or self.headers.get("Authorization") != "Bearer " + self.server.key:
            self.send_error(403)
            return
        payload = json.dumps({"object": "list", "data": [{"id": sigit.MODEL, "object": "model"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(payload)

    def do_POST(self):
        self.server.requests["post"] += 1
        super().do_POST()


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


class GatewayTurn(Turn):
    def response(self, body):
        if not any(row["role"] == "user" and self.marker in json.dumps(row["content"])
                   for row in body["messages"]):
            return {"content": "siGit gateway fixture"}, "stop"
        return super().response(body)


def body(session, marker):
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "session_model",
            "model": MODEL_ID, "options": {"full_access": False, "acp_permission_mode": "approve-reads"},
            "messages": [{"role": "user", "content": marker}]}


def observe_gateway_process(owner, runtime):
    proc = Path("/proc")
    pid, _ = candidate_status(owner["pid"])
    identities = linux_descendant_chain(proc, pid, owner)
    linux_isolation(proc, pid, owner, os.geteuid(), filters=2)
    files = runtime["files"]
    architecture = runtime["target"].removesuffix("-unknown-linux-gnu")
    loader = Path(INTERPRETERS[architecture]).name
    require(sha256(proc / str(pid) / "exe") == files["libraries/" + loader]["sha256"],
            "siGit mapped loader differs from the approved output")
    linux_executable_mapping(proc, pid, "app/package/sigit", files["package/sigit"]["sha256"])
    return identities


def turn(url, query, sid, server, owner, runtime, workers, previous=(), *, inject_write=False):
    probe = server.probe = GatewayTurn("gateway turn " + secrets.token_hex(12), previous,
                                       hold=True, inject_write=inject_write)
    with ThreadPoolExecutor(max_workers=1) as work:
        pending = work.submit(request, url, "/chat/stream" + query, body(sid, probe.marker), timeout=180)
        try:
            deadline = time.monotonic() + 90
            while not probe.started.wait(0.05):
                if pending.done():
                    pending.result()
                    raise AssertionError("siGit gateway ended before the synthetic upstream")
                require(time.monotonic() < deadline,
                        "siGit gateway turn did not reach the synthetic upstream")
            live = observe_gateway_process(owner, runtime)
            workers.update((item["pid"], item["start"]) for item in live)
        finally:
            probe.release.set()
        rows = events(pending.result(timeout=60))
    text = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
    require(probe.reply in text and sum(row["type"] == "chat.done" for row in rows) == 1
            and all(row["type"] not in ("chat.error", "chat.tool") for row in rows)
            and probe.requests == 1 and probe.failure is None,
            "siGit gateway streaming reply or read-only boundary failed")
    return probe.reply


def check_reaped(workers):
    deadline = time.monotonic() + 5
    remaining = set(workers)
    while remaining:
        for pid, start in tuple(remaining):
            try:
                still_running = linux_process_stat(Path("/proc"), pid)["start"] == start
            except FileNotFoundError:
                still_running = False
            if not still_running:
                remaining.remove((pid, start))
        if remaining:
            require(time.monotonic() < deadline, "siGit isolation process survived gateway shutdown")
            time.sleep(0.05)


def configure(url, workspace, server):
    get(url, "/global/config", {
        "workspace_dir": str(workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "sigit"},
            "defaults": {"skills": {"mode": "fixed", "value": []}, "mcp": {"mode": "fixed", "value": []}}}},
        "providers": {PROVIDER: {"api": f"http://127.0.0.1:{server.server_port}/v1",
            "adapter": "openai-compatible",
            "models": {sigit.MODEL: {"status": "active", "tool_call": True,
                                    "limit": {"context": 100000, "output": 1024}}}}},
    }, method="PATCH")
    connection = get(url, "/provider/connections", {
        "provider_id": PROVIDER, "method_id": "api-key", "input": {"key": server.key},
    })["connection"]["connection_id"]
    get(url, f"/provider/connections/{connection}/select", method="POST")
    return connection


def run(args, report):
    arch = host_architecture()
    recipe, review = review_inputs(args.review, args.isolation)
    runtime = review["runtime"]
    require(runtime["target"] == f"{arch}-unknown-linux-gnu",
            "siGit v7 gateway and reviewed runtime must use the same architecture")
    verify_files(inspect_artifact(args.candidate.absolute(), arch), runtime)
    require(sha256(args.gateway_bin) == args.gateway_sha256, "unexpected experimental gateway binary")
    report.update(architecture=arch, revision=runtime["revision"], gateway_sha256=args.gateway_sha256)
    owner = {}
    workers = set()
    with tempfile.TemporaryDirectory(prefix="sigit-reviewed-gateway-") as folder:
        root = Path(folder).resolve()
        workspace = root / "workspace"
        workspace.mkdir(mode=0o700)
        env = environment(root)
        binary, report["gateway"] = verify_binary(args.gateway_bin, "gateway", arch, workspace, env)
        query = "?" + urlencode({"directory": str(workspace)})

        def started(pid):
            owner.update(linux_process_stat(Path("/proc"), pid))

        with model_server(ModelHandler, secrets.token_hex(24)) as server:
            server.requests = {"get": 0, "post": 0}
            with gateway(str(binary), root, env, cwd=workspace, reuse_database=True,
                         verify_cleanup=True, on_started=started) as url:
                report["stage"] = "installation"
                check_installation(url, Path(env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime",
                                   args.candidate, runtime)
                report["cold_install"] = report["idempotent_install"] = True
                report["cache_rejections"] = 3
                report["stage"] = "selection"
                server.probe = GatewayTurn("preflight only")
                connection = configure(url, workspace, server)
                caps = get(url, "/acp-model-source/sigit")["model_source_capabilities"]
                require({"source": "session_model", "status": "supported"} in caps
                        and {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"} in caps,
                        "unexpected approved siGit source capabilities")
                sid = get(url, "/session" + query, {})["id"]
                options = get(url, f"/session/{sid}/acp-model-source" + query, {
                    "agent": "sigit", "selection": {"source": "session_model", "model": MODEL_ID},
                }, method="PUT", timeout=180)
                require(options["selected_model"]["source"] == "session_model"
                        and options["selected_model"]["model"] == MODEL_ID, "siGit source selection did not persist")
                report["stage"] = "two_turns"
                first = turn(url, query, sid, server, owner, runtime, workers)
                second = turn(url, query, sid, server, owner, runtime, workers, [first], inject_write=True)
                summary = get(url, f"/session/{sid}/ui/summary" + query)
                require(summary["agent_binding"]["acp_agent"] == "sigit"
                        and summary["full_access"] is False, "unexpected siGit binding or permission mode")
                require(get(url, "/permission" + query) == [], "siGit read-only turn requested a tool grant")
                require(not any(root.rglob("unrequested-write")), "siGit unexpectedly wrote fixture file")
                report["completed_turns"] = 2
            check_reaped(workers)
            workers.clear()
            with gateway(str(binary), root, env, cwd=workspace, reuse_database=True,
                         verify_cleanup=True, on_started=started) as url:
                report["stage"] = "recovery"
                restored = get(url, f"/session/{sid}/acp-options" + query)
                require(restored["selected_model"]["model"] == MODEL_ID, "siGit lost selected model after restart")
                turn(url, query, sid, server, owner, runtime, workers, [second])
                report["completed_turns"] += 1
                report["stage"] = "revoke"
                get(url, f"/provider/connections/{connection}", method="DELETE")
                before = dict(server.requests)
                try:
                    denial = events(request(url, "/chat/stream" + query, body(sid, secrets.token_hex(12))))
                    rejected = any(row["type"] == "chat.error" for row in denial) and not any(
                        row["type"] == "chat.done" for row in denial)
                except GatewayError as error:
                    rejected = error.status in (400, 401, 403)
                require(rejected and before == server.requests,
                        "siGit made an upstream request after connection revocation")
                report["revoke_upstream_requests"] = 0
            report["stage"] = "cleanup"
            check_reaped(workers)
            report["upstream_requests"] = server.requests
            report["gateway_cleanup"] = True
    report["stage"] = "complete"
    report["experimental_install_and_session_passed"] = True
    report["source_tree_sha256"] = recipe["prepared_tree_sha256"]
    report["isolation_receipt_sha256"] = review["isolation_receipt_sha256"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="mode", required=True)
    stamp = commands.add_parser("prepare")
    stamp.add_argument("checkout", type=Path)
    integration = commands.add_parser("run")
    for mode in (stamp, integration):
        mode.add_argument("--review", type=Path, help="independent v7 experiment approval")
        mode.add_argument("--isolation", type=Path, help="native v7 isolation receipt for the same target")
    for name in ("gateway-bin", "candidate", "output"):
        integration.add_argument("--" + name, required=True, type=Path)
    integration.add_argument("--gateway-sha256", required=True)
    args = parser.parse_args()
    if args.mode == "prepare":
        prepare(args.checkout.absolute(), args.review, args.isolation)
        return
    report = {"stage": "inputs", "experimental_only": True,
              "experimental_install_and_session_passed": False, "production_approved": False}
    with args.output.open("x") as stream:
        try:
            run(args, report)
        except Exception as error:
            report["error_type"] = type(error).__name__
            if isinstance(error, AssertionError):
                report["assertion"] = str(error)
            if isinstance(error, GatewayError):
                report["http_status"] = error.status
            raise SystemExit(f"siGit experiment failed at {report['stage']}: {report['error_type']}") from None
        finally:
            json.dump(report, stream, indent=2, sort_keys=True)
            stream.write("\n")


if __name__ == "__main__":
    main()
