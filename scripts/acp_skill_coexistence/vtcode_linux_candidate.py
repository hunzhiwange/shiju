"""Exercise an unpinned VT Code candidate under the production Linux sandbox."""

import argparse
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler
import json
import os
from pathlib import Path
import re
import secrets
import signal
import socketserver
import stat
import subprocess
import sys
import tempfile
from threading import Thread
import time

from verify_acp_integration import Process, require, text_updates
from verify_acp_linux_backend import host_architecture, sha256, verify_elf

MODEL = "vtcode-fixture"
WORKSPACE = "/tmp/work"
CONFIG = "/run/shiju/vtcode.toml"
SOCKET = "/run/shiju/relay.sock"


class Upstream(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_POST(self):
        relay = self.server
        size = int(self.headers.get("Content-Length", "0"))
        if not 0 < size <= 4 * 1024 * 1024:
            self.send_error(400)
            return
        if relay.revoked or self.headers.get("Authorization") != f"Bearer {relay.token}":
            relay.denied_count += 1
            self.send_error(401)
            return
        body = json.loads(self.rfile.read(size))
        if self.path != "/v1/chat/completions" or body.get("model") != MODEL:
            self.send_error(400)
            return
        relay.requests.append(body)
        reply = {
            "id": "vtcode-fixture", "object": "chat.completion", "created": 1, "model": MODEL,
            "choices": [{"index": 0, "finish_reason": "stop",
                         "message": {"role": "assistant", "content": relay.reply}}],
        }
        payload = json.dumps(reply).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


def launch_config(token, provider="fixture", model=MODEL):
    provider, model = json.dumps(provider), json.dumps(model)
    return f'''# shiju-relay-bearer = {token}
providers_whitelist = [{provider}]
[agent]
provider = {provider}
default_model = {model}
reasoning_effort = "none"
[[custom_providers]]
name = {provider}
display_name = {provider}
base_url = "http://127.0.0.1:1/v1"
model = {model}
models = [{model}]
api_format = "openai-chat"
supports_tools = true
[permissions]
deny = ["bash", "write_stdin"]
[tools]
profile = "advanced_vtcode"
[tools.policies]
exec_command = "deny"
write_stdin = "deny"
apply_patch = "prompt"
[acp]
enabled = true
[acp.zed]
enabled = true
transport = "stdio"
'''


def children(pid):
    pending = [pid]
    seen = set()
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        for task in Path(f"/proc/{current}/task").glob("*/children"):
            try:
                pending.extend(map(int, task.read_text().split()))
            except FileNotFoundError:
                continue
    return seen


def seccomp_filters(status):
    count = re.search(r"^Seccomp_filters:\s+(\d+)$", status, re.M)
    require(count is not None, "seccomp filter count is unavailable")
    return int(count[1])


def network_interfaces(proc):
    return {line.split(":", 1)[0].strip() for line in
            (proc / "net/dev").read_text().splitlines()[2:]}


def observe_sandbox(launcher, diagnostics, expect_exec_lock):
    matched = re.search(r"^sandbox_pid=(\d+)$", diagnostics.read_text(), re.M)
    require(matched is not None, "sandbox startup emitted no process ID")
    sandbox_pid = int(matched[1])
    pids = children(sandbox_pid)
    require(sandbox_pid in children(launcher), "sandbox process escaped the launcher")
    _, count = sandbox_process(pids, expect_exec_lock)
    return pids, count


def sandbox_process(pids, expect_exec_lock):
    for pid in sorted(pids):
        proc = Path(f"/proc/{pid}")
        try:
            if proc.joinpath("cmdline").read_bytes().split(b"\0")[:1] != [b"/app/entry"]:
                continue
            status = proc.joinpath("status").read_text()
            mounts = [line.split() for line in proc.joinpath("mountinfo").read_text().splitlines()]
        except FileNotFoundError:
            continue
        require(re.search(r"^NoNewPrivs:\s+1$", status, re.M) is not None, "no_new_privs absent")
        require(re.search(r"^Seccomp:\s+2$", status, re.M) is not None, "sandbox filter absent")
        for destination in (CONFIG, SOCKET, WORKSPACE):
            require(any(row[4] == destination and "ro" in row[5].split(",") for row in mounts),
                    f"read-only sandbox mount missing for {destination}")
        host = Path("/proc/self")
        try:
            require(os.readlink(proc / "ns/user") != os.readlink(host / "ns/user"),
                    "candidate uses the host user namespace")
            require(os.readlink(proc / "ns/net") != os.readlink(host / "ns/net"),
                    "candidate uses the host network namespace")
        except PermissionError:
            # VT Code disables ptrace. The kernel still exposes the UID map
            # and network device list to the launcher.
            require((proc / "uid_map").read_text() != (host / "uid_map").read_text(),
                    "candidate has the host UID map")
            require(network_interfaces(proc) == {"lo"} and network_interfaces(host) != {"lo"},
                    "cannot distinguish candidate network from host network")
        count = None
        if expect_exec_lock:
            count = seccomp_filters(status)
            baseline = seccomp_filters((host / "status").read_text())
            require(count >= baseline + 2, "candidate lacks its second seccomp filter")
        return pid, count
    raise AssertionError("could not identify the candidate inside the sandbox")


def prompt(process, session, text):
    return process.call("session/prompt", {
        "sessionId": session, "prompt": [{"type": "text", "text": text}],
    })


def close_candidate(process, observed, evidence):
    launcher = process.child
    owned = children(launcher.pid)
    observed.update(owned)
    with ExitStack() as stack:
        targets = []
        for pid in sorted(owned - {launcher.pid}):
            try:
                fd = os.pidfd_open(pid)
            except ProcessLookupError:
                continue
            stack.callback(os.close, fd)
            if pid in children(launcher.pid):
                targets.append(fd)

        evidence["cleanup_method"] = "eof"
        launcher.stdin.close()
        try:
            launcher.wait(timeout=0.5)
        except subprocess.TimeoutExpired:
            # Match the host's Linux EOF/TERM/KILL sequence for the sandbox.
            # Leave the thin launcher alive so it can reap its direct child.
            for signum, name, timeout in (
                (signal.SIGTERM, "sigterm", 1.0), (signal.SIGKILL, "sigkill", 0.5),
            ):
                for fd in targets:
                    try:
                        signal.pidfd_send_signal(fd, signum)
                    except ProcessLookupError:
                        continue
                    evidence["cleanup_method"] = name
                try:
                    launcher.wait(timeout=timeout)
                except subprocess.TimeoutExpired:
                    continue
                break
        process.close()

    evidence["launcher_exit"] = launcher.returncode
    deadline = time.monotonic() + 2
    while True:
        remaining = sum(Path(f"/proc/{pid}").exists() for pid in observed)
        if remaining == 0 or time.monotonic() >= deadline:
            evidence["remaining_observed_processes"] = remaining
            break
        time.sleep(0.02)


def run(args, evidence, diagnostics):
    arch, libc = host_architecture()
    target = f"{arch}-unknown-linux-gnu"
    exe, launcher = args.binary.resolve(strict=True), args.launcher.resolve(strict=True)
    verify_elf(exe, arch)
    verify_elf(launcher, arch)
    build_receipt = args.build_receipt.resolve(strict=True)
    receipt = json.loads(build_receipt.read_text())
    require(receipt["target"] == target and receipt["executable_sha256"] == sha256(exe),
            "candidate does not match the build receipt")
    evidence.update(target=target, glibc=libc, non_root=True, executable_sha256=sha256(exe),
                    build_receipt_sha256=sha256(build_receipt), launcher_sha256=sha256(launcher))
    checks = evidence["checks"]
    evidence["stage"] = "initialize"
    with tempfile.TemporaryDirectory(prefix="vt46-", dir="/tmp") as path:
        root = Path(path)
        config = root / "vtcode.toml"
        sock = root / "relay.sock"
        token = secrets.token_hex(32)
        data = launch_config(token).encode()
        with open(config, "xb", opener=lambda path, flags: os.open(path, flags, 0o600)) as out:
            out.write(data)
        with socketserver.UnixStreamServer(str(sock), Upstream) as relay:
            os.chmod(sock, 0o600)
            require(stat.S_IMODE(root.stat().st_mode) == 0o700, "request directory mode")
            require(stat.S_IMODE(sock.stat().st_mode) == 0o600, "request socket mode")
            relay.token, relay.revoked = token, False
            relay.requests, relay.denied_count = [], 0
            relay.reply = "VTCODE_LINUX_" + secrets.token_hex(12)
            thread = Thread(target=relay.serve_forever, daemon=True)
            thread.start()
            evidence["stage"] = "readonly_fixture"
            try:
                with diagnostics.with_name("readonly.stderr.log").open("wb") as stderr:
                    readonly = subprocess.run(
                        [str(launcher), str(launcher), str(sock), str(config)],
                        cwd=root, env={}, input=b"1" if args.expect_exec_lock else b"",
                        stdout=subprocess.PIPE,
                        stderr=stderr, timeout=15,
                    )
                evidence["readonly_probe_exit"] = readonly.returncode
                expected = [b"vtcode-readonly-mounts-verified"]
                if args.expect_exec_lock:
                    expected.append(b"vtcode-threads-only-and-exec-verified")
                require(readonly.returncode == 0
                        and readonly.stdout.splitlines() == expected, "sandbox fixture failed")
                if args.expect_exec_lock:
                    checks["threads_only_fixture"] = True
                    checks["exec_lock_fixture"] = True
            except Exception:
                relay.shutdown()
                thread.join(timeout=5)
                raise
            evidence["stage"] = "initialize"
            process = Process([str(launcher), str(exe), str(sock), str(config)], root, {}, diagnostics)
            observed = set()
            try:
                hello, _ = process.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
                require(hello["protocolVersion"] == 1, "ACP protocol version")
                version = hello.get("agentInfo", {}).get("version", "")
                require(version.split("+")[0] == receipt["version"], "candidate version")
                evidence["acp_version"] = version
                evidence["stage"] = "sandbox"
                observed, count = observe_sandbox(process.child.pid, diagnostics, args.expect_exec_lock)
                checks.update(bubblewrap=True, user_namespace=True, seccomp=True, readonly_config=True)
                if count is not None:
                    evidence["candidate_seccomp_filters"] = count
                evidence["stage"] = "model"
                new, _ = process.call("session/new", {"cwd": WORKSPACE, "mcpServers": []})
                session = new["sessionId"]
                first = "VT Code first " + secrets.token_hex(8)
                second = "VT Code second " + secrets.token_hex(8)
                for text in (first, second):
                    result, frames = prompt(process, session, text)
                    require(result["stopReason"] == "end_turn" and relay.reply in "".join(text_updates(frames)),
                            "candidate did not complete a model turn")
                require(len(relay.requests) == 2, "expected one authenticated request per turn")
                require(all(request.get("stream") is False for request in relay.requests), "unexpected model wire")
                history = json.dumps(relay.requests[1]["messages"])
                require(first in history and second in history, "candidate omitted prior turn")
                checks["unix_relay"] = True
                evidence["model_requests"] = len(relay.requests)
                evidence["stage"] = "revocation"
                relay.revoked = True
                third = "VT Code revoked " + secrets.token_hex(8)
                try:
                    _, frames = prompt(process, session, third)
                except AssertionError:
                    frames = []
                require(relay.denied_count > 0 and len(relay.requests) == 2, "revoked fixture reached upstream")
                require(relay.reply not in "".join(text_updates(frames)), "reply after revocation")
                checks["fixture_revocation"] = True
                evidence["rejected_model_requests"] = relay.denied_count
                require(config.read_bytes() == data, "request configuration changed")
            finally:
                try:
                    close_candidate(process, observed, evidence)
                finally:
                    relay.shutdown()
                    thread.join(timeout=5)
            evidence["stage"] = "cleanup"
            require(evidence["launcher_exit"] in (
                (0,) if evidence["cleanup_method"] == "eof" else (0, 1)
            ), "sandbox child did not exit as requested")
            require(evidence["remaining_observed_processes"] == 0, "sandbox left observed PIDs")
        sock.unlink()
    require(not root.exists(), "private fixture state still present")
    checks["cleanup"] = True
    evidence["stage"] = "complete"


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--build-receipt", type=Path, required=True)
    cli.add_argument("--launcher", type=Path, required=True)
    cli.add_argument("--output", type=Path, required=True)
    cli.add_argument("--expect-exec-lock", action="store_true",
                     help="require the reviewed threads-only launch and supplier exec lock")
    args = cli.parse_args()
    args.output.mkdir(mode=0o700)
    evidence = {"scope": "real candidate and production sandbox with synthetic Unix model endpoint",
                "checks": {}, "passed": False}
    os.umask(0o077)
    try:
        run(args, evidence, args.output / "sandbox.stderr.log")
        evidence["passed"] = True
    except Exception as error:
        evidence["error_type"] = type(error).__name__
        raise
    finally:
        (args.output / "candidate-probe.json").write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    sys.exit(main())
