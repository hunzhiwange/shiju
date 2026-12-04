#!/usr/bin/env python3
"""Prepare and test the Harn ARM64 gates in an isolated gateway snapshot."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import mmap
import os
from pathlib import Path
import re
import secrets
import shutil
import stat
import sys
from threading import Event
import tempfile
import time
from urllib.parse import urlencode

from acp_skill_coexistence import harn
from verify_acp_approval import GatewayError, environment, gateway, request
from verify_acp_integration import require
from verify_acp_linux_backend import (
    host_architecture, linux_descendant_chain, linux_executable_mapping, linux_isolation,
    linux_process_stat, sha256, verify_binary, verify_elf,
)
from verify_acp_skill_coexistence import model_server

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/dev/acp/mcp-acceptance/linux"
MANIFEST = Path("patches/acp-model-source/harn/linux.json")
TARGET = "aarch64-unknown-linux-gnu"
INSTALL = "/desktop/acp-install/harn"
INSTALLED = "/global/config/acp/installed"
DEFAULTS = "/global/config/acp/defaults"
PROVIDER = "harn-readonly-experiment"
PROFILE = "acp-harn"
MODEL_ID = f"{PROVIDER}/{harn.MODEL}"
READ_CALL = "call_harn_gateway_fixture_read"
LOW_FIXTURE_OUTPUT_LIMIT = 1024
PROC = Path("/proc")
CONFIG_SCHEMA = "crates/libs/agent-config/src/store/schema.sql"


def review_inputs():
    envelope = json.loads((EVIDENCE / "harn-arm64-gateway-experiment.json").read_text())
    receipt_path = EVIDENCE / "harn-arm64-remapped-repro.json"
    manifest_path = ROOT / MANIFEST
    receipt = json.loads(receipt_path.read_text())
    production = json.loads(manifest_path.read_text())
    comparison, worker = receipt["comparison"], receipt["worker"]
    require(envelope["experimental_only"] is True and envelope["production_approved"] is False
            and envelope["gateway_executed"] is False and envelope["target"] == TARGET
            and re.fullmatch(r"[0-9a-f]{40}", envelope["snapshot_revision"]) is not None
            and sha256(receipt_path) == envelope["native_receipt_sha256"]
            and sha256(manifest_path) == envelope["production_manifest_sha256"]
            and receipt["inputs"]["rust_host"] == TARGET
            and receipt["inputs"]["recipe"] == production["build_recipe"] == envelope["recipe"]
            and comparison["engine_byte_comparison_equal"] is True
            and comparison["bundle_members_with_matching_sha256"] == 7
            and comparison["comparison_output_sha256"] == envelope["independent_bundle_comparison_sha256"]
            and comparison["engine_sha256"] == envelope["engine_sha256"]
            and comparison["build_receipt_sha256"] == envelope["prebuilt_files"]["build-receipt.json"]
            and worker["run"] == worker["passed"] == 1 and worker["exit_code"] == 0
            and worker["authenticated_synthetic_chat_requests"] == 5
            and worker["native_pid_namespace_and_dual_seccomp"] is True
            and worker["matching_process_and_relay_baseline"] is True
            and receipt["production_pins_enabled"] is False,
            "Harn experiment inputs differ from the independent ARM64 evidence")
    require(production["reviewed_engine_sha256"] == production["reviewed_prebuilt_files"] == {}
            and production["reviewed_install_targets"] == production["reviewed_model_targets"] == [],
            "expected closed Harn production gates")
    require(set(envelope["prebuilt_files"]) == {"LICENSE-APACHE", "LICENSE-MIT", "build-receipt.json"},
            "incomplete Harn review inputs")
    overlay = dict(production, reviewed_engine_sha256={TARGET: envelope["engine_sha256"]},
                   reviewed_prebuilt_files={TARGET: envelope["prebuilt_files"]},
                   reviewed_install_targets=[TARGET], reviewed_model_targets=[TARGET],
                   experimental_snapshot_revision=envelope["snapshot_revision"])
    return envelope, overlay, (json.dumps(overlay, indent=2) + "\n").encode()


def verify_snapshot_files(checkout, files):
    for name, expected in files.items():
        source = checkout / name
        require(source.resolve(strict=True) == source and sha256(source) == expected,
                f"experimental Harn snapshot source differs from the fixed input: {name}")


def prepare(checkout):
    require(checkout.resolve(strict=True) == checkout and not checkout.is_relative_to(ROOT)
            and not any(os.path.lexists(path / ".git") for path in (checkout, *checkout.parents)),
            "experimental Harn manifest requires a separate extracted git archive")
    envelope, _, content = review_inputs()
    verify_snapshot_files(checkout, envelope["snapshot_files"])
    manifest = checkout / MANIFEST
    require(manifest.resolve(strict=True) == manifest and manifest.stat().st_nlink == 1
            and sha256(manifest) == envelope["production_manifest_sha256"],
            "snapshot must start with the closed production Harn manifest")
    manifest.write_bytes(content)
    print(sha256(manifest))


def verify_bundle(path, overlay):
    pins = {**overlay["files"], **overlay["reviewed_prebuilt_files"][TARGET],
            "harn-native": overlay["reviewed_engine_sha256"][TARGET]}
    mode = path.lstat()
    require(path.resolve(strict=True) == path and stat.S_ISDIR(mode.st_mode)
            and mode.st_uid == os.geteuid() and stat.S_IMODE(mode.st_mode) == 0o700
            and {member.name for member in path.iterdir()} == set(pins), "invalid Harn bundle layout")
    for name, expected in pins.items():
        member = path / name
        info = member.lstat()
        mode = 0o700 if name in ("harn", "harn-native") else 0o600
        require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1 and info.st_uid == os.geteuid()
                and stat.S_IMODE(info.st_mode) == mode and sha256(member) == expected,
                "Harn bundle member differs from its reviewed bytes or permissions")
    verify_elf(path / "harn-native", "aarch64")


def get(url, route, body=None, *, method=None, timeout=60):
    return json.loads(request(url, route, body, method, timeout=timeout))


def install_checks(url, root, candidate, overlay, evidence):
    installed = root / overlay["directory"]
    offered = root / "candidates" / overlay["directory"]
    require(not root.exists() and get(url, INSTALL)["supported"] is True
            and get(url, INSTALLED)["harn"] is False, "expected an approved, cold Harn gateway")
    evidence["rejections"] = []

    def install():
        return get(url, INSTALL + "?report=true", {}, method="POST", timeout=310)

    def reject(label, detail):
        reply = install()
        require(reply["success"] is False and detail in reply["message"]
                and not os.path.lexists(installed) and get(url, INSTALLED)["harn"] is False,
                "Harn rejection did not preserve the cold install state")
        evidence["rejections"].append(label)

    reject("missing_candidate", "Missing Harn Linux prebuilt cache")
    offered.parent.mkdir(mode=0o700, parents=True)
    shutil.copytree(candidate, offered, symlinks=True)
    license_path = offered / "LICENSE-MIT"
    original = license_path.read_bytes()
    license_path.write_bytes(original + b"\ntampered experiment\n")
    reject("tampered_license", "checksum mismatch")
    license_path.unlink()
    license_path.symlink_to(candidate / "LICENSE-MIT")
    reject("symlink", "missing or redirected")
    license_path.unlink()
    license_path.write_bytes(original)
    license_path.chmod(0o600)
    hardlink = offered.parent / "fixture-hardlink"
    os.link(license_path, hardlink)
    reject("hardlink", "file metadata")
    hardlink.unlink()
    offered_identity = offered.stat()
    require(install()["success"] is True and not os.path.lexists(offered)
            and os.path.samestat(offered_identity, installed.stat()), "Harn cold install did not publish the candidate inode")
    identity = installed.stat()
    require(install()["success"] is True and os.path.samestat(identity, installed.stat()),
            "Harn repeated installation replaced the verified bundle")
    defaults = get(url, DEFAULTS)["harn"]
    require(get(url, INSTALLED)["harn"] is True and defaults["command"] == str(installed / "harn")
            and defaults.get("args", []) == [] and not defaults.get("env"),
            "Harn default discovery differs from the published entry")
    verify_bundle(installed, overlay)
    evidence.update(cold_install=True, atomic_publish=True, default_discovery=True,
                    idempotent_install=True, verified_members=7)


class ModelHandler(harn.Handler):
    def parse_request(self):
        parsed = super().parse_request()
        if parsed:
            self.server.http_requests.append((self.command == "POST", self.path == "/v1/chat/completions"))
        return parsed

    def do_GET(self):
        if self.path != "/v1/models" or self.headers.get("Authorization") != "Bearer " + self.server.key:
            self.send_error(403)
            return
        data = json.dumps({"object": "list", "data": [{"object": "model", "id": harn.MODEL}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


class Chat:
    def __init__(self, *, previous=None, read_value=None):
        self.prompt, self.reply = ("HARN_GATEWAY_" + secrets.token_hex(12) for _ in range(2))
        self.previous, self.read_value = previous, read_value
        self.untrusted_history = "HARN_CLIENT_HISTORY_" + secrets.token_hex(12) if previous else None
        self.started, self.release = Event(), Event()
        self.requests, self.failure = 0, None

    def response(self, body):
        require(body["model"] == harn.MODEL and body["stream"] is True, "unexpected Harn Chat request")
        messages = body["messages"]
        if self.requests == 0:
            require(any(row["role"] == "user" and self.prompt in json.dumps(row["content"])
                        for row in messages), "fixture request lacks the bound user prompt")
            if self.previous is not None:
                user_text = "\n".join(chat_text(row["content"]) for row in messages if row["role"] == "user")
                history = user_text.partition("<conversation_history>\n")[2].partition(
                    "\n</conversation_history>")[0]
                require(f"[assistant]\n{self.previous}" in history,
                        "Harn continuation lacks the persisted assistant reply")
                require(self.untrusted_history not in json.dumps(messages)
                        and all(row.get("tool_call_id") != READ_CALL for row in messages)
                        and all(call.get("id") != READ_CALL for row in messages for call in (row.get("tool_calls") or [])),
                        "Harn replay forwarded client history or a historical tool frame")
        self.requests += 1
        if self.requests == 1:
            self.started.set()
            require(self.release.wait(45), "Harn fixture request was not released")
            if self.read_value is not None:
                require(self.read_value not in json.dumps(messages)
                        and any(tool["function"]["name"] == "read_file" for tool in body["tools"]),
                        "approved read is unavailable or disclosed before the tool call")
                return {"tool_calls": [{"index": 0, "id": READ_CALL, "type": "function",
                                        "function": {"name": "read_file", "arguments": json.dumps({
                                            "path": "/tmp/work/probe.txt"})}}]}, "tool_calls"
        elif self.read_value is not None:
            require(self.requests == 2 and any(row["role"] == "tool" and row["tool_call_id"] == READ_CALL
                                               and self.read_value in json.dumps(row["content"])
                                               for row in messages), "Harn lost the original read result ID")
        else:
            require(self.requests == 2 and any("restate it briefly" in json.dumps(row["content"])
                                               for row in messages), "unexpected Harn completion confirmation")
        return {"content": self.reply}, "stop"


def chat_text(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(part["text"] for part in content if part.get("type") == "text")
    return ""


def body(session, workspace, probe):
    messages = [{"role": "user", "content": probe.prompt}]
    if probe.untrusted_history is not None:
        messages.insert(0, {"role": "assistant", "content": probe.untrusted_history})
    return {"session_id": session, "agent": PROFILE, "acp_model_source": "session_model", "model": MODEL_ID,
            "options": {"cwd": str(workspace), "full_access": False, "acp_permission_mode": "approve-reads"},
            "messages": messages}


def events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def observe_worker(owner, digest):
    candidates = []
    for path in PROC.iterdir():
        if not path.name.isdecimal():
            continue
        try:
            args = (path / "cmdline").read_bytes().rstrip(b"\0").split(b"\0")[1:]
            if args == [b"serve", b"acp", b"--session-environment", b"isolated", b"/run/shiju/config/agent.harn"]:
                candidates.append((path, linux_descendant_chain(PROC, int(path.name), owner)))
        except (FileNotFoundError, ProcessLookupError, PermissionError, ValueError):
            continue
    require(len(candidates) == 1, "expected one live Harn Worker owned by the gateway")
    path, chain = candidates[0]
    linux_isolation(PROC, int(path.name), owner, os.geteuid(), filters=2)
    linux_executable_mapping(PROC, int(path.name), "app/entry", digest)
    relay = (path / "root/run/shiju/relay.sock").stat()
    require(stat.S_ISSOCK(relay.st_mode), "Harn Worker did not mount its private relay socket")
    return {(row["pid"], row["start"]) for row in chain}, (relay.st_dev, relay.st_ino)


def require_reaped(identities, relays):
    deadline = time.monotonic() + 10
    while True:
        for pid, start in tuple(identities):
            try:
                live = linux_process_stat(PROC, pid)["start"] == start
            except (FileNotFoundError, ProcessLookupError):
                live = False
            if not live:
                identities.discard((pid, start))
        sockets = set()
        for path in Path("/tmp").glob("shiju-acp-relay-*/relay.sock"):
            try:
                info = path.stat()
                sockets.add((info.st_dev, info.st_ino))
            except (FileNotFoundError, PermissionError):
                continue
        if not identities and not (sockets & relays):
            return
        require(time.monotonic() < deadline, "Harn Worker or relay survived cleanup")
        time.sleep(0.05)


@contextmanager
def active_turn(url, query, data, server, probe, observe):
    server.probe = probe
    request_id = secrets.token_hex(16)
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(request, url, "/chat/stream" + query, data,
                              extra_headers={"X-VW-Stream-Request-ID": request_id}, timeout=150)
        try:
            deadline = time.monotonic() + 90
            while not probe.started.wait(0.05):
                if pending.done():
                    pending.result()
                    raise AssertionError("Harn stream ended before authenticated upstream")
                require(time.monotonic() < deadline, "Harn stream did not reach authenticated upstream")
            require(probe.requests == 1 and probe.failure is None, "unexpected first Harn upstream observation")
            observe()
            yield request_id, pending
        finally:
            probe.release.set()


def configure(url, workspace, query, server, output_limit):
    endpoint = f"http://127.0.0.1:{server.server_port}/v1"
    get(url, "/global/config", {"workspace_dir": str(workspace),
        "agents": {PROFILE: {"enabled": True, "runtime": {"kind": "acp", "backend": "harn"},
            "defaults": {"skills": {"mode": "fixed", "value": []}, "mcp": {"mode": "fixed", "value": []}}}},
        "providers": {PROVIDER: {"api": endpoint, "adapter": "openai-compatible",
            "models": {harn.MODEL: {"status": "active", "tool_call": True,
                                     "limit": {"context": 100000, "output": output_limit}}}}},
    }, method="PATCH")
    connection = get(url, "/provider/connections", {"provider_id": PROVIDER, "method_id": "api-key",
                        "input": {"key": server.key}})["connection"]["connection_id"]
    get(url, f"/provider/connections/{connection}/select", method="POST")
    capabilities = get(url, "/acp-model-source/harn")["model_source_capabilities"]
    require({"source": "session_model", "status": "supported"} in capabilities
            and {"source": "cli_local", "status": "unsupported", "reason": "unsupported_cli"} in capabilities,
            "unexpected Harn model sources")
    # Reserve a draft so bound selection happens before the first turn commits it.
    session = get(url, "/session" + query, {})["id"]
    selection = {"source": "session_model", "model": MODEL_ID}
    get(url, f"/session/{session}/acp-model-source" + query,
        {"agent": "harn", "selection": selection}, method="PUT", timeout=150)
    options = get(url, f"/session/{session}/acp-options" + query)
    require(all(options["selected_model"][key] == value for key, value in selection.items()),
            "gateway did not persist the selected Harn binding")
    return connection, session


def model_checks(url, query, workspace, server, observe, evidence, *, first_turn_only, output_limit):
    connection, session = configure(url, workspace, query, server, output_limit)
    read_marker = secrets.token_hex(24)
    (workspace / "probe.txt").write_text(read_marker)
    first = Chat(read_value=read_marker)
    evidence["completed_turns"] = 0
    second = Chat(previous=first.reply)
    turns = [("first_turn", first)]
    if not first_turn_only:
        turns.append(("continuation", second))
    for label, probe in turns:
        evidence["stage"] = label
        with active_turn(url, query, body(session, workspace, probe), server, probe, observe) as (_, pending):
            probe.release.set()
            rows = events(pending.result(timeout=90))
        text = "".join(row["delta"] for row in rows if row["type"] == "chat.delta")
        require(probe.reply in text and probe.requests == 2 and probe.failure is None
                and sum(row["type"] == "chat.done" for row in rows) == 1
                and all(row["type"] != "chat.error" for row in rows), "Harn bound streaming turn failed")
        evidence["completed_turns"] += 1
        if label == "continuation":
            evidence["trusted_continuation"] = True
    summary = get(url, f"/session/{session}/ui/summary" + query)
    require(summary["agent_binding"]["acp_agent"] == "harn" and summary["full_access"] is False,
            "unexpected Harn session binding or permission context")
    evidence.update(read_call_correlated=True, authenticated_completed_turn_requests=first.requests + second.requests)
    if first_turn_only:
        return

    evidence["stage"] = "cancellation"
    probe = Chat(previous=second.reply)
    with active_turn(url, query, body(session, workspace, probe), server, probe, observe) as (request_id, pending):
        deadline = time.monotonic() + 15
        stop = get(url, f"/chat/stream/{request_id}/stop" + query, {}, method="POST", timeout=15)
        rows = events(pending.result(timeout=max(0, deadline - time.monotonic())))
        require(stop["cancelled"] is True and time.monotonic() <= deadline
                and sum(row["type"] == "chat.error" and row.get("error") == "cancelled" for row in rows) == 1
                and all(row["type"] != "chat.done" for row in rows), "Harn in-flight cancellation failed")
    evidence["cancellation"] = True

    evidence["stage"] = "revocation"
    probe = Chat()
    with active_turn(url, query, body(session, workspace, probe), server, probe, observe) as (_, pending):
        before = len(server.http_requests)
        request(url, f"/provider/connections/{connection}", method="DELETE", timeout=20)
        try:
            require_denial(lambda: pending.result(timeout=20))
        finally:
            evidence["active_revocation_additional_upstream_requests"] = len(server.http_requests) - before
        require(evidence["active_revocation_additional_upstream_requests"] == 0,
                "Harn reached upstream after active revocation")
    before = len(server.http_requests)
    try:
        require_denial(lambda: request(url, "/chat/stream" + query, body(session, workspace, Chat()), timeout=30))
    finally:
        evidence["post_revocation_upstream_requests"] = len(server.http_requests) - before
    require(evidence["post_revocation_upstream_requests"] == 0,
            "revoked Harn connection received an upstream request")
    evidence["active_revocation"] = True


def require_denial(stream):
    try:
        rows = events(stream())
    except GatewayError as error:
        require(error.status in (400, 401, 403), "unexpected Harn revocation HTTP result")
    else:
        require(any(row["type"] == "chat.error" for row in rows)
                and all(row["type"] != "chat.done" for row in rows), "revoked Harn turn was not denied")


def run(args, evidence):
    require(host_architecture()[0] == "aarch64", "Harn experiment requires an ARM64 GNU guest")
    envelope, overlay, content = review_inputs()
    verify_snapshot_files(ROOT, {name: digest for name, digest in envelope["snapshot_files"].items()
                                if name.startswith("scripts/") or name == CONFIG_SCHEMA})
    verify_bundle(args.candidate, overlay)
    require(args.gateway_bin.resolve(strict=True) == args.gateway_bin
            and sha256(args.gateway_bin) == args.gateway_sha256, "unexpected experimental gateway binary")
    with args.gateway_bin.open("rb") as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as elf:
        require(elf.find(content) >= 0, "gateway binary lacks the exact Harn experiment overlay")
    identities, relays, owner = set(), set(), {}
    evidence.update(snapshot_revision=envelope["snapshot_revision"], engine_sha256=envelope["engine_sha256"])
    with tempfile.TemporaryDirectory(prefix="harn-reviewed-gateway-") as folder:
        root = Path(folder).resolve()
        workspace = root / "workspace"
        workspace.mkdir(mode=0o700)
        env = environment(root)
        env.update(PATH="/usr/bin:/bin", VIBEWINDOW_DISABLE_MODELS_FETCH="1")
        binary, evidence["gateway"] = verify_binary(args.gateway_bin, "gateway", "aarch64", workspace, env)
        query = "?" + urlencode({"directory": str(workspace)})

        def observe():
            chain, relay = observe_worker(owner, envelope["engine_sha256"])
            identities.update(chain)
            relays.add(relay)

        with model_server(ModelHandler, secrets.token_hex(24)) as server:
            server.probe, server.http_requests = Chat(), []
            try:
                with gateway(str(binary), root, env, cwd=workspace, verify_cleanup=True, ready_timeout=90,
                             on_started=lambda pid: owner.update(linux_process_stat(PROC, pid))) as url:
                    evidence["stage"] = "installation"
                    install_checks(url, Path(env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime",
                                   args.candidate, overlay, evidence)
                    evidence["stage"] = "bound_selection"
                    model_checks(url, query, workspace, server, observe, evidence,
                                 first_turn_only=args.first_turn_only, output_limit=args.fixture_output_limit)
            finally:
                failed = sys.exc_info()[0] is not None
                if not failed:
                    evidence["stage"] = "cleanup"
                evidence["observed_worker_identities"] = len(identities)
                evidence["observed_relays"] = len(relays)
                evidence["synthetic_http_requests"] = len(server.http_requests)
                evidence["synthetic_chat_posts"] = sum(post and chat for post, chat in server.http_requests)
                try:
                    require_reaped(identities, relays)
                    require(not any((root / "tmp").glob("shiju-harn-session-*")), "Harn session staging survived")
                    require(evidence["observed_worker_identities"] > 0 and evidence["observed_relays"] > 0,
                            "Harn experiment observed no sandbox or relay")
                    evidence["worker_cleanup"] = True
                except (OSError, AssertionError):
                    evidence["worker_cleanup"] = False
                    if not failed:
                        raise
    evidence.update(stage="complete", gateway_cleanup=True,
                    first_turn_passed=True, experimental_passed=not args.first_turn_only)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="mode", required=True)
    sub.add_parser("prepare").add_argument("checkout", type=Path)
    launch = sub.add_parser("run")
    for name in ("gateway-bin", "candidate", "output"):
        launch.add_argument("--" + name, required=True, type=Path)
    launch.add_argument("--gateway-sha256", required=True)
    launch.add_argument("--first-turn-only", action="store_true")
    launch.add_argument("--fixture-output-limit", type=int, choices=(LOW_FIXTURE_OUTPUT_LIMIT, harn.MODEL_OUTPUT_LIMIT),
                        default=harn.MODEL_OUTPUT_LIMIT, help="declared output limit for the synthetic Chat model")
    args = parser.parse_args()
    os.umask(0o077)
    if args.mode == "prepare":
        prepare(args.checkout.absolute())
        return
    evidence = {"stage": "inputs", "experimental_only": True,
                "first_turn_only": args.first_turn_only, "first_turn_passed": False,
                "fixture_output_limit": args.fixture_output_limit,
                "experimental_passed": False, "production_approved": False}
    with args.output.open("x") as output:
        try:
            run(args, evidence)
        except Exception as error:
            evidence["error_type"] = type(error).__name__
            if isinstance(error, GatewayError):
                evidence["http_status"] = error.status
            elif isinstance(error, AssertionError):
                evidence["assertion"] = str(error)
            raise SystemExit(f"Harn experiment failed at {evidence['stage']}: {type(error).__name__}") from None
        finally:
            json.dump(evidence, output, indent=2, sort_keys=True)
            output.write("\n")


if __name__ == "__main__":
    main()
