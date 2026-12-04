"""Collect ARM64 VT Code Gateway evidence in an isolated acceptance account."""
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
import subprocess
import sys
import tempfile
from threading import Event
import time
from urllib.parse import urlencode

from verify_acp_approval import GatewayError, environment, gateway, request
from verify_acp_integration import Process, require, text_updates
from verify_acp_linux_backend import host_architecture, linux_descendant_chain, linux_process_stat, sha256, verify_elf
from verify_acp_skill_coexistence import model_server
from . import vtcode
from .vtcode_linux_candidate import (WORKSPACE, children, close_candidate, launch_config, observe_sandbox,
                                     prompt, sandbox_process)

AGENT = "vtcode"
PROVIDER = "vtcode-linux-fixture"
MODEL = f"{PROVIDER}/{vtcode.MODEL}"
INSTALL = "/desktop/acp-install/vtcode"
ARCH = "aarch64"
TARGET = f"{ARCH}-unknown-linux-gnu"
CONTRACT = vtcode.ROOT / "patches/acp-model-source/vtcode/linux.json"
PINS = {"vtcode": "executable_sha256", "build-receipt.json": "build_receipt_sha256",
        "isolation-receipt.json": "isolation_receipt_sha256"}
ARM64_REFERENCE = {"vtcode": "f42a9ca7b753df69ccc7619083c2565175219ae392f2bec71ba6a50200ee5679",
                   "build-receipt.json": "01e572cd09fa2dc94f7437ad30318d6e9b53e96a7672453439406bfecc5cddd9"}
LAUNCHER = "7a9b98adf09916d26eba6676023e34b79d5261a8bf17fa48296b8b9bfaee54b0"


def read_json(path):
    return json.loads(path.read_text())


def verify_candidate(payload):
    for name, digest in ARM64_REFERENCE.items():
        require(sha256(payload / name) == digest, f"fixed ARM64 input mismatch for {name}")
    verify_elf(payload / "vtcode", ARCH)
    build = read_json(payload / "build-receipt.json")
    require(build["target"] == TARGET and build["version"] == vtcode.VERSION
            and build["executable_sha256"] == ARM64_REFERENCE["vtcode"], "build receipt identity mismatch")
    return build


def source_only(payload, manifest):
    """Prepare a source contract in a disposable export. Do not add release pins."""
    require(manifest.resolve() != CONTRACT.resolve(), "source preparation requires an exported manifest")
    manifest.write_text(json.dumps(source_contract(payload, manifest), indent=2) + "\n")


def source_contract(payload, manifest):
    contract = read_json(manifest)
    require(all(value is None for review in contract["managed_runtime"]["targets"].values()
                for value in review.values()), "exported manifest already has review pins")
    old = contract["managed_source_candidate"]
    build = verify_candidate(payload)
    source = build["source"]
    require(build["patched_tree_sha256"] == source["patched_tree_sha256"], "build source tree identity mismatch")
    fixed_patches = source["patches_in_order"]
    require(len(old["patches_in_order"]) == 5 and len(fixed_patches) == 7
            and fixed_patches[:5] == old["patches_in_order"], "source patch order mismatch")
    for key in old.keys() - {"patches_in_order", "patched_tree_sha256"}:
        require(old[key] == source[key], f"fixed source identity mismatch for {key}")
    for patch in fixed_patches:
        require(sha256(manifest.parent / patch["file"]) == patch["sha256"], "source patch digest mismatch")
    contract["managed_source_candidate"] = source
    return contract


def preflight(payload, contract):
    runtime = contract["managed_runtime"]
    review = runtime["targets"][TARGET]
    require(all(re.fullmatch(r"[0-9a-f]{64}", review.get(key) or "") for key in PINS.values()),
            "ARM64 release review is absent from this acceptance build source")
    require({path.name for path in payload.iterdir()} == set(PINS), "unexpected reviewed payload members")
    build = verify_candidate(payload)
    require(build["source"] == contract["managed_source_candidate"], "candidate and source contract differ")
    for name, key in PINS.items():
        require(sha256(payload / name) == review[key], f"review digest mismatch for {name}")
    receipt = read_json(payload / "isolation-receipt.json")
    require(receipt["target"] == TARGET and receipt["non_root"] is True
            and receipt["executable_sha256"] == review["executable_sha256"]
            and receipt["build_receipt_sha256"] == review["build_receipt_sha256"], "isolation receipt identity mismatch")
    for name in ("bubblewrap", "user_namespace", "seccomp", "readonly_config", "unix_relay", "revocation", "cleanup"):
        require(receipt["checks"].get(name) is True, f"missing independently reviewed isolation check {name}")
    return runtime, review


def binding_candidate(args, evidence):
    token = sys.stdin.read()
    require(re.fullmatch(r"[0-9a-f]{64}", token), "invalid candidate lease")
    require(args.root == Path.cwd(), "candidate working directory mismatch")
    with tempfile.TemporaryDirectory(prefix="vt-native-", dir=args.root) as temp:
        root = Path(temp)
        config, diagnostics = root / "vtcode.toml", root / "native.log"
        fd = os.open(config, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "w") as output:
            output.write(launch_config(token, PROVIDER, vtcode.MODEL))
        process = Process([args.launcher, args.candidate, args.socket, config], root, {}, diagnostics)
        observed = set()
        try:
            evidence["phase"] = "initialize"
            hello, _ = process.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
            require(hello["protocolVersion"] == 1 and hello["agentInfo"]["version"].split("+")[0] == vtcode.VERSION,
                    "ACP version mismatch")
            observed, filters = observe_sandbox(process.child.pid, diagnostics, True)
            evidence.update(acp_handshake=True, candidate_seccomp_filters=filters, readonly_mounts=True)
            evidence["phase"] = "native_model"
            session, _ = process.call("session/new", {"cwd": WORKSPACE, "mcpServers": []})
            result, frames = prompt(process, session["sessionId"], "VT Code Gateway binding probe")
            require(result["stopReason"] == "end_turn" and "VTCODE_GATEWAY_RELAY_VERIFIED" in "".join(text_updates(frames)),
                    "native candidate did not receive the bound model's reply")
            evidence["native_model_reply"] = True
        finally:
            close_candidate(process, observed, evidence)
        require(evidence["remaining_observed_processes"] == 0, "candidate process leaked")


def revocation(args, evidence):
    verify_candidate(args.payload)
    require(sha256(args.launcher) == LAUNCHER, "fixed ARM64 launcher mismatch")
    verify_elf(args.launcher, ARCH)
    verify_elf(args.test_bin, ARCH)
    evidence.update(target=TARGET, artifacts=ARM64_REFERENCE, test_sha256=sha256(args.test_bin), launcher_sha256=LAUNCHER)
    require(args.test_bin.is_absolute() and args.launcher.is_absolute() and args.payload.is_absolute(),
            "absolute input paths are required")
    with tempfile.TemporaryDirectory(prefix="vt46-bind-", dir="/tmp") as home:
        root = Path(home).resolve()
        env = environment(root)
        env.update(PATH="/usr/bin:/bin", VIBEWINDOW_TEST_ROOT=str(root), VIBEWINDOW_DISABLE_MODELS_FETCH="1",
                   SHIJU_VTCODE_TEST_CANDIDATE=str(args.payload / "vtcode"),
                   SHIJU_VTCODE_TEST_LAUNCHER=str(args.launcher))
        run = subprocess.run([args.test_bin, "vtcode_linux_arm64_gateway_binding_revocation", "--exact",
                              "--ignored", "--test-threads=1", "--nocapture"], cwd=root, env=env,
                             capture_output=True, text=True, timeout=120)
        line = next((line for line in run.stdout.splitlines() if "VTCODE_BINDING_EVIDENCE " in line), "")
        evidence.update(test_exit=run.returncode, test_count=int("1 passed" in run.stdout))
        if run.returncode != 0 or not line:
            detail = (run.stderr or run.stdout).replace("vtcode-private-connection-fixture", "[redacted]")
            evidence["test_failure"] = re.sub(r"(?i)(bearer\s+\S+|[0-9a-f]{64})", "[redacted]", detail)[-2500:]
        require(run.returncode == 0 and evidence["test_count"] == 1 and line, "isolated gateway binding test failed")
        evidence["gateway_binding"] = json.loads(line.partition("VTCODE_BINDING_EVIDENCE ")[2])


@contextmanager
def tampered(path):
    with path.open("r+b") as stream:
        offset = stream.seek(-1, os.SEEK_END)
        original = stream.read(1)
        stream.seek(offset)
        stream.write(bytes([original[0] ^ 1]))
        stream.flush()
        try:
            yield
        finally:
            stream.seek(offset)
            stream.write(original)


def until(check, reason, seconds=5):
    deadline = time.monotonic() + seconds
    while not check():
        require(time.monotonic() < deadline, reason)
        time.sleep(0.05)


class ModelHandler(vtcode.Handler):
    def do_POST(self):
        self.server.observations.append("POST")
        super().do_POST()

    def do_GET(self):
        self.server.observations.append("GET")
        if self.path != "/v1/models" or self.headers.get("Authorization") != "Bearer " + self.server.key:
            self.send_error(403)
            return
        data = json.dumps({"object": "list", "data": [{"id": vtcode.MODEL, "object": "model"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


class ChatProbe:
    def __init__(self):
        self.prompt, self.reply = (f"VT Code private fixture {secrets.token_hex(16)}" for _ in range(2))
        self.started, self.release = Event(), Event()
        self.failure = None
        self.requests = 0

    def response(self, body):
        require(body.get("model") == vtcode.MODEL, "selected model changed")
        require(any(row["role"] == "user" and self.prompt in json.dumps(row.get("content"))
                    for row in body["messages"]), "selected model did not receive this prompt")
        self.requests += 1
        self.started.set()
        require(self.release.wait(15), "sandbox observation timed out")
        return {"content": self.reply}, "stop"


def stream_events(stream):
    return [json.loads(line[6:]) for line in stream.splitlines() if line.startswith("data: {")]


def redact(text):
    text = re.sub(r"(/(?:session|provider/connections)/)[^/ ?]+", r"\1[id]", text)
    return re.sub(r"(?i)\bbearer\s+\S+|\b[0-9a-f]{48,64}\b", "[redacted]", text)


def public_gateway(args, evidence):
    contract = read_json(CONTRACT)
    runtime, review = preflight(args.payload, contract)
    verify_elf(args.gateway_bin, ARCH)
    with args.gateway_bin.open("rb") as binary, mmap.mmap(binary.fileno(), 0, access=mmap.ACCESS_READ) as elf:
        require(elf.find(CONTRACT.read_bytes()) >= 0, "gateway ELF lacks the exact private review contract")
    evidence.update(target=TARGET, review=review, gateway_sha256=sha256(args.gateway_bin), checks={}, phase="startup",
                    experimental_only=True, production_approved=False,
                    launch_entry="configured_reviewed" if args.configured_entry else "default_reviewed")
    with tempfile.TemporaryDirectory(prefix="vt46-api-", dir="/tmp") as temp:
        root = Path(temp).resolve()
        env = environment(root)
        env.update(PATH="/usr/bin:/bin", VIBEWINDOW_DISABLE_MODELS_FETCH="1")
        bin_dir, workspace = root / "bin", root / "workspace"
        for path in (bin_dir, workspace):
            path.mkdir(mode=0o700)
        binary = Path(shutil.copyfile(args.gateway_bin, bin_dir / "shiju"))
        binary.chmod(0o700)
        package = bin_dir / runtime["packaged_directory"] / TARGET
        package.mkdir(parents=True, mode=0o700)
        for name in PINS:
            Path(shutil.copyfile(args.payload / name, package / name)).chmod(0o700 if name == AGENT else 0o600)
        install_root = Path(env["VIBEWINDOW_CONFIG_DIR"]) / "acp-runtime"
        installed = install_root / runtime["directory"]
        private_tmp = Path(env["TMPDIR"])
        owner, observed, resources = {}, {}, []
        proc = Path("/proc")

        def reap_check():
            def gone(pid, start):
                try:
                    return linux_process_stat(proc, pid)["start"] != start
                except FileNotFoundError:
                    return True

            identities = dict(observed)
            if owner:
                identities[owner["pid"]] = owner["start"]
            until(lambda: all(gone(pid, start) for pid, start in identities.items())
                  and not any(path.exists() for path in resources)
                  and not list(private_tmp.glob("shiju-vt-*"))
                  and not list(private_tmp.glob("shiju-acp-launch-*")), "gateway, sandbox or request resource leaked")

        try:
            with gateway(binary, root, env, cwd=workspace, verify_cleanup=True, ready_timeout=90,
                         on_started=lambda pid: owner.update(linux_process_stat(proc, pid))) as url:
                run_public(url, workspace, package, installed, private_tmp, owner, observed, resources, evidence,
                           configured_entry=args.configured_entry)
        except Exception:
            try:
                reap_check()
                evidence["checks"]["failure_cleanup"] = {"gateway_exited": bool(owner),
                                                          "observed_sandbox_processes_reaped": len(observed),
                                                          "request_resources_remaining": 0}
            except AssertionError:
                evidence["checks"]["failure_cleanup"] = {"error": "gateway, sandbox or request resource leaked"}
            raise
        finally:
            gateway_log = root / "gateway.log"
            if args.gateway_log is not None and gateway_log.is_file():
                with args.gateway_log.open("x") as output, gateway_log.open(encoding="utf-8", errors="replace") as log:
                    for line in log:
                        output.write(redact(line))
        evidence["phase"] = "cleanup"
        reap_check()
        evidence["checks"]["cleanup"] = {"verified_processes_exited": len(observed),
                                         "private_resources_removed": len(resources)}


def run_public(url, workspace, package, installed, private_tmp, owner, observed, resources, evidence, *, configured_entry):
    def api(route, body=None, method=None):
        return json.loads(request(url, route, body, method, timeout=90))

    def visible():
        return api("/global/config/acp/installed").get(AGENT) is True

    def supports_model():
        return any(row["source"] == "session_model" and row["status"] == "supported"
                   for row in api("/acp-model-source/vtcode")["model_source_capabilities"])

    def clean_stage():
        until(lambda: not list(installed.parent.glob(".install-vtcode-*")), "installer stage leaked")

    def installed_identity():
        require({p.name for p in installed.iterdir()} == set(PINS), "published payload has unexpected members")
        return {name: (sha256(installed / name), (installed / name).stat().st_ino) for name in PINS}

    checks = evidence["checks"]
    evidence["phase"] = "cold_install_tamper"
    require(api(INSTALL)["supported"] is True and not visible() and not supports_model(), "cold discovery unexpectedly enabled VT Code")
    checks["packaged_tamper_rejected"] = []
    for name in PINS:
        with tampered(package / name):
            report = api(INSTALL + "?report=true", method="POST")
            require(report.get("success") is False and not installed.exists(), f"cold install accepted tampered {name}")
            clean_stage()
            checks["packaged_tamper_rejected"].append(name)

    evidence["phase"] = "install_and_discovery"
    require(api(INSTALL + "?report=true", method="POST")["success"] is True, "reviewed installation failed")
    spec = api("/global/config/acp/defaults")[AGENT]
    require(visible() and supports_model() and spec["command"] == str(installed / AGENT)
            and spec["args"] == ["acp"], "default discovery did not select the reviewed ACP entry")
    baseline = installed_identity()
    require(all(baseline[name][0] == evidence["review"][key] for name, key in PINS.items()),
            "published payload differs from the review")
    require(api(INSTALL + "?report=true", method="POST")["success"] is True and installed_identity() == baseline,
            "repeat install changed the verified payload")
    clean_stage()
    checks["repeat_install_and_default_discovery"] = True

    with model_server(ModelHandler, secrets.token_hex(24)) as server:
        server.observations, server.probe = [], ChatProbe()
        query = "?" + urlencode({"directory": str(workspace)})
        api("/global/config", {"workspace_dir": str(workspace), "agents": {"acp-vtcode": {
            "enabled": True, "runtime": {"kind": "acp", "backend": AGENT},
            "defaults": {key: {"mode": "fixed", "value": []} for key in ("skills", "mcp")}}},
            "providers": {PROVIDER: {"api": f"http://127.0.0.1:{server.server_port}/v1", "adapter": "openai-compatible",
                "models": {vtcode.MODEL: {"status": "active", "tool_call": True,
                                           "limit": {"context": 100000, "output": 1024}}}}}}, "PATCH")
        connection = api("/provider/connections", {"provider_id": PROVIDER, "method_id": "api-key",
                                                  "input": {"key": server.key}})["connection"]["connection_id"]
        connection_path = f"/provider/connections/{connection}"
        api(connection_path + "/select", method="POST")
        session = api("/session" + query, {})["id"]
        option = f"/session/{session}/acp-model-source" + query
        selection = {"agent": AGENT, "selection": {"source": "session_model", "model": MODEL}}
        if configured_entry:
            evidence["phase"] = "default_selection_control"
            require(spec["env"] == {"VT_ACP_ENABLED": "1", "VT_ACP_ZED_ENABLED": "1"},
                    "unexpected default VT Code environment")
            try:
                api(option, selection, "PUT")
            except GatewayError as error:
                require(error.status == 400 and "Bound ACP launches require a gateway-owned model environment" in str(error),
                        "unexpected default VT Code selection failure")
                checks["default_selection_rejected"] = {"status": error.status, "reason": redact(str(error))}
            else:
                raise AssertionError("default VT Code selection works; run the default acceptance entry")
            override = {"command": spec["command"], "args": spec["args"], "env": {}}
            api("/global/config", {"acp": {AGENT: override}}, "PATCH")
            saved = api("/global/config")["acp"][AGENT]
            require(all(saved.get(name, {}) == value for name, value in override.items()),
                    "configured VT Code entry did not preserve the verified path, args and empty environment")
            checks["configured_entry_readback"] = True
        checks["installed_tamper_rejected"] = []
        evidence["phase"] = "installed_tamper"
        for name in PINS:
            with tampered(installed / name):
                require(not visible() and not supports_model(), f"discovery accepted tampered {name}")
                seen = len(server.observations)
                try:
                    api(option, selection, "PUT")
                except GatewayError as error:
                    require(error.status in (400, 403, 409), "unexpected rejection for tampered payload")
                else:
                    raise AssertionError(f"model selection accepted tampered {name}")
                require(len(server.observations) == seen, "tampered entry contacted upstream")
                checks["installed_tamper_rejected"].append(name)
        evidence["phase"] = "session_model"
        require(installed_identity() == baseline and visible(), "fixture did not restore the installed payload")
        selected = api(option, selection, "PUT")["selected_model"]
        evidence["phase"] = "session_model_readback"
        readback = api(f"/session/{session}/acp-options" + query)["selected_model"]
        require(all(item["source"] == "session_model" and item["model"] == MODEL for item in (selected, readback)),
                "selected connection did not round-trip")
        checks["session_model_selection_readback"] = True
        chat = {"session_id": session, "agent": "acp-vtcode", "model": MODEL, "acp_model_source": "session_model",
                "options": {"cwd": str(workspace), "full_access": False},
                "messages": [{"role": "user", "content": server.probe.prompt}]}
        route = "/chat/stream" + query

        def observe_revocation():
            request(url, connection_path, method="DELETE", timeout=90)
            revoked = dict(chat, messages=[{"role": "user", "content": "VT Code revoked " + secrets.token_hex(16)}])
            seen = len(server.observations)
            try:
                rows = stream_events(request(url, route, revoked, timeout=90))
                kinds = {row["type"] for row in rows}
                result = {"rejected": "chat.error" in kinds and "chat.done" not in kinds,
                          "errors": [redact(str(row.get("error", "")))[:1024]
                                     for row in rows if row["type"] == "chat.error"]}
            except GatewayError as error:
                result = {"rejected": error.status in (400, 401, 403, 409),
                          "gateway_status": error.status, "error": redact(str(error))[:1024]}
            result.update(connection_deleted=True, upstream_calls=len(server.observations) - seen)
            return result

        evidence["phase"] = "chat"
        before_turn = len(server.observations)
        with ThreadPoolExecutor(max_workers=1) as pool:
            pending = pool.submit(request, url, route, chat, timeout=90)
            try:
                until(lambda: server.probe.started.is_set() or pending.done(), "upstream was not reached", seconds=75)
                if not server.probe.started.is_set():
                    rows = stream_events(pending.result())
                    evidence["stream_event_types"] = [row["type"] for row in rows]
                    evidence["stream_errors"] = [redact(str(row.get("error", "")))[:1024]
                                                 for row in rows if row["type"] == "chat.error"]
                    evidence["turn_upstream_calls"] = len(server.observations) - before_turn
                    if configured_entry and not evidence["turn_upstream_calls"] and any(
                        "vtcode on Linux requires a current full access grant for native tools" in reason
                        for reason in evidence["stream_errors"]
                    ):
                        # Keep the launch failure while measuring public connection invalidation.
                        try:
                            checks["revocation_after_chat_blocked"] = observe_revocation()
                        except GatewayError as error:
                            checks["revocation_after_chat_blocked"] = {"error": redact(str(error))[:1024]}
                    raise AssertionError("gateway turn ended before the selected model")
                sandbox_pid, filters = sandbox_process(children(owner["pid"]) - {owner["pid"]}, True)
                proc = Path("/proc")
                chain = linux_descendant_chain(proc, sandbox_pid, owner)
                observed.update((row["pid"], row["start"]) for row in chain)
                for pid in children(chain[-1]["pid"]) - observed.keys():
                    try:
                        observed[pid] = linux_process_stat(proc, pid)["start"]
                    except FileNotFoundError:
                        continue
                sockets = [path for path in private_tmp.glob("shiju-vt-*/relay.sock") if path.is_socket()]
                configs = [path for path in private_tmp.glob("shiju-acp-launch-*/vtcode.toml") if path.is_file()]
                require(len(sockets) == len(configs) == 1, "private relay or config not observed")
                resources.extend(path.parent for path in sockets + configs)
                require(all(stat.S_IMODE(path.stat().st_mode) == 0o700 for path in resources)
                        and all(stat.S_IMODE(path.stat().st_mode) == 0o600 for path in sockets + configs),
                        "request resources were not private")
                checks["sandbox"] = {"ancestor_depth": len(chain), "readonly_mounts": True,
                                     "seccomp_filters": filters, "private_unix_socket": True}
            finally:
                server.probe.release.set()
            rows = stream_events(pending.result())
        types = [row["type"] for row in rows]
        evidence["stream_event_types"] = types
        require(types.count("chat.done") == 1 and "chat.error" not in types and server.probe.failure is None
                and server.probe.requests == 1
                and server.probe.reply in "".join(row["delta"] for row in rows if row["type"] == "chat.delta"),
                "formal model turn did not complete")
        checks["session_model"] = True

        evidence["phase"] = "session_revocation"
        revoke = checks["session_revocation"] = observe_revocation()
        require(revoke["rejected"] and revoke["upstream_calls"] == 0,
                "revoked selection reached the provider or was not rejected")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="mode", required=True)
    prepare = commands.add_parser("prepare-source")
    prepare.add_argument("--payload", type=Path, required=True)
    prepare.add_argument("--exported-manifest", type=Path, required=True)
    for name, binary in (("revocation", "--test-bin"), ("public", "--gateway-bin")):
        command = commands.add_parser(name)
        command.add_argument(binary, type=Path, required=True)
        command.add_argument("--payload", type=Path, required=True)
        command.add_argument("--output", type=Path, required=True)
        if name == "revocation":
            command.add_argument("--launcher", type=Path, required=True)
        else:
            command.add_argument("--gateway-log", type=Path)
            command.add_argument("--configured-entry", action="store_true")
    candidate = commands.add_parser("binding-candidate")
    for name in ("candidate", "launcher", "socket", "root"):
        candidate.add_argument(name, type=Path)
    args = parser.parse_args()
    if args.mode == "prepare-source":
        source_only(args.payload, args.exported_manifest)
        return 0
    evidence = {"mode": args.mode, "status": "failed", "phase": "preflight"}
    try:
        require(host_architecture()[0] == ARCH and os.geteuid() != 0, "requires non-root native ARM64 GNU Linux")
        {"revocation": revocation, "public": public_gateway, "binding-candidate": binding_candidate}[args.mode](args, evidence)
        evidence["status"] = "passed"
    except Exception as error:
        evidence["error_type"] = type(error).__name__
        if isinstance(error, GatewayError):
            evidence["gateway_status"] = error.status
            if args.mode == "public":
                evidence["gateway_error"] = redact(str(error))[:1024]
        elif isinstance(error, AssertionError) and args.mode != "binding-candidate":
            evidence["reason"] = str(error)
    output = json.dumps(evidence, indent=2, sort_keys=True) + "\n"
    if args.mode == "binding-candidate":
        print(output, end="")
    else:
        with args.output.open("x") as path:
            path.write(output)
    return int(evidence["status"] != "passed")


if __name__ == "__main__":
    sys.exit(main())
