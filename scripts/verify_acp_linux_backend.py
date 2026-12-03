#!/usr/bin/env python3
"""Verify one built-in ACP backend through a private production gateway on Linux GNU.

Drivers implement run(context) and return one dictionary per phase in PHASES.
For a passing phase, use context.request(phase, ...) for the gateway observation
and context.effect(phase, condition) for an independently observed effect.
For example, a model effect can compare the selected model with the model
actually received by context.model_fixture(). An HTTP success or a capability
declaration alone is insufficient. Use context.check(phase, condition) for
additional assertions. Drivers own their supplier-specific contexts and processes.

Return {"status": "passed"} for passing phases and add "upstream": "loopback"
or "supplier" to each passing model phase. For an observed versioned rejection,
return {"status": "not_supported", "reason": "unsupported_by_version"} after
checking the gateway response with context.rejection(phase, condition).
For missing evidence use "blocked" and a code from BLOCKED_REASONS. A failed
phase may use "failed" with no extra fields. No message text, paths, payloads,
or credentials belong in phase results.

The report records full and offline outcomes. Offline acceptance requires a
passed loopback model source and observed evidence for all applicable offline
phases. A model phase blocked solely by unavailable credentials is reported
under full.authorization_gaps. --offline-only selects the offline exit status
without changing driver execution. The top-level passed still reflects full
acceptance; each passing model phase records its actual upstream.
Gateway teardown failures are recorded in gateway_cleanup_error. An earlier
driver or report exception keeps its stage and category in error.

Binary contracts: shiju --version, acp --build-version, and aionrs-acp --version.
The native acp query must report compiled metadata. Its package --version can
walk the build path looking for package.json and return 0.0.0-unknown. A binary
without its version query is blocked until the owning task provides the query.

Linux host baseline, on both x86_64 and aarch64, from the repository root:
  python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli --bin shiju && python3 scripts/verify_acp_integration.py --linux-platform --shiju "$CARGO_TARGET_DIR/debug/shiju"'
"""
import argparse
from contextlib import ExitStack, contextmanager, redirect_stderr, redirect_stdout
import hashlib
from io import BytesIO
from importlib import import_module
import json
import os
from pathlib import Path
import platform
import re
import secrets
import signal
import stat
import struct
import subprocess
import tempfile
import time

from acp_model_source_fixture import ModelFixture
from verify_acp_approval import GatewayError, environment, gateway, request
from verify_acp_integration import ROOT, owned_session_pids, platform_process
from verify_acp_model_source import Unavailable
from verify_acp_skill_coexistence import mcp_server

REGISTRY = ROOT / "crates/libs/acp-agent-registry/src/agent_registry.rs"
DRIVERS = ROOT / "scripts/acp_skill_coexistence"
ELF_MACHINES = {"x86_64": 62, "aarch64": 183}
BINARIES = {
    "gateway": ("shiju", "--version"),
    "acp": ("vw-acp", "--build-version"),
    "aionrs": ("aionrs-acp", "--version"),
}
MODEL_PHASES = ("cli_local", "session_model")
PHASES = ("installation", "launch", *MODEL_PHASES, "continuation", "cancellation",
          "recovery", "mounts", "approval", "cleanup")
OPTIONAL_PHASES = frozenset((*MODEL_PHASES, "recovery", "mounts", "approval"))
BLOCKED_REASONS = frozenset((
    "artifact_unavailable", "credential_unavailable", "runtime_unavailable",
    "capability_unverified", "source_unverified", "gateway_route_unavailable",
))
VERSION = r"\d{1,9}\.\d{1,9}\.\d{1,9}(?:-(?:alpha|beta|rc|dev)(?:\.\d{1,9})?)?"
DEFAULT_TIMEOUT = 600


class DeadlineExceeded(BaseException):
    pass


class AcceptanceError(Exception):
    def __init__(self, category, *, status="failed", phase=None, process_exit_code=None):
        super().__init__(category)
        self.category = category
        self.status = status
        self.phase = phase
        self.process_exit_code = process_exit_code


def canonical_keys():
    source = REGISTRY.read_text(encoding="utf-8")
    definitions = source.split("const BUILT_IN_AGENT_DEFINITIONS:", 1)[1].split("\n];", 1)[0]
    names = re.findall(r'^\s*name: ("[a-z0-9-]+"|[A-Z0-9_]+),$', definitions, re.M)
    keys = []
    for name in names:
        if not name.startswith('"'):
            name, = re.findall(rf'\bconst {name}: &str = ("[a-z0-9-]+");', source)
        keys.append(name.strip('"'))
    if len(keys) != definitions.count("BuiltInAgentDefinition {") or not keys:
        raise RuntimeError("Could not read canonical ACP keys from the built-in registry")
    return sorted(keys)


def host_architecture():
    machine = platform.machine()
    if (platform.system() != "Linux" or machine not in ELF_MACHINES
            or os.getuid() == 0 or os.geteuid() == 0):
        raise AcceptanceError("requires_non_root_linux_gnu", status="blocked")
    try:
        libc = os.confstr("CS_GNU_LIBC_VERSION")
    except ValueError:
        libc = None
    if not libc or not re.fullmatch(r"glibc \d+\.\d+", libc):
        raise AcceptanceError("requires_non_root_linux_gnu", status="blocked")
    return machine, libc.split()[1]


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_elf(path, architecture):
    if not stat.S_ISREG(path.stat().st_mode) or not os.access(path, os.X_OK):
        raise AcceptanceError("binary_not_executable")
    with path.open("rb") as file:
        header = file.read(64)
    if len(header) != 64 or header[:7] != b"\x7fELF\x02\x01\x01":
        raise AcceptanceError("invalid_elf")
    kind, machine, version = struct.unpack_from("<HHI", header, 16)
    if kind not in (2, 3) or version != 1 or struct.unpack_from("<H", header, 52)[0] != 64:
        raise AcceptanceError("invalid_elf")
    if machine != ELF_MACHINES[architecture]:
        raise AcceptanceError("binary_architecture_mismatch")


def verify_binary(path, role, architecture, cwd, env):
    path = path.resolve(strict=True)
    verify_elf(path, architecture)
    name, flag = BINARIES[role]
    result = subprocess.run([str(path), flag], cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=10)
    matched = re.fullmatch(rf"{re.escape(name)} ({VERSION})".encode(), result.stdout.strip())
    if result.returncode != 0 or not matched:
        raise AcceptanceError("binary_version_unverified", status="blocked",
                              process_exit_code=result.returncode)
    return path, {"version": matched[1].decode("ascii"), "sha256": sha256(path)}


def linux_process_stat(proc, pid):
    """Host PID identity, independent of the child's SID and mount namespace."""
    fields = (proc / str(pid) / "stat").read_bytes().rsplit(b")", 1)[1].split()
    return {"pid": pid, "ppid": int(fields[1]), "start": int(fields[19])}


def linux_descendant_chain(proc, pid, owner):
    chain = []
    seen = set()
    while pid != owner["pid"]:
        if pid in seen or pid <= 1 or len(chain) >= 64:
            raise ValueError("Process is outside the current gateway ancestry")
        seen.add(pid)
        current = linux_process_stat(proc, pid)
        chain.append(current)
        pid = current["ppid"]
    if not chain or linux_process_stat(proc, owner["pid"]) != owner:
        raise ValueError("Gateway process identity changed")
    return chain


def linux_isolation(proc, pid, owner, uid, *, filters):
    status = {}
    for line in (proc / str(pid) / "status").read_text().splitlines():
        if ":" in line:
            name, value = line.split(":", 1)
            status[name] = value.strip()
    if (status.get("NoNewPrivs") != "1" or status.get("Seccomp") != "2"
            or int(status.get("Seccomp_filters", "0")) < filters
            or [int(value) for value in status.get("Uid", "").split()] != [uid] * 4):
        raise ValueError("Missing current-user seccomp and no-new-privileges boundary")
    for namespace in ("user", "net", "pid"):
        child = os.readlink(proc / str(pid) / "ns" / namespace)
        parent = os.readlink(proc / str(owner["pid"]) / "ns" / namespace)
        if child == parent:
            raise ValueError("Missing private process namespace")


def linux_executable_mapping(proc, pid, namespace_path, digest):
    """Compare VMAs with the in-namespace file, not its old installed inode."""
    path = proc / str(pid) / "root" / namespace_path
    before = path.stat()
    if not stat.S_ISREG(before.st_mode) or sha256(path) != digest:
        raise ValueError("Mapped executable payload differs from pin")
    expected_device = f"{os.major(before.st_dev):x}:{os.minor(before.st_dev):x}"
    found = False
    for line in (proc / str(pid) / "maps").read_text().splitlines():
        row = line.split(None, 5)
        if len(row) >= 5 and "x" in row[1]:
            # Leading zeros in proc's device representation have no meaning.
            device = ":".join(f"{int(value, 16):x}" for value in row[3].split(":"))
            if device == expected_device and int(row[4]) == before.st_ino:
                found = True
    if not found or not os.path.samestat(before, path.stat()):
        raise ValueError("Pinned in-namespace executable is not mapped")


def sandboxed_candidate_proof(proc, pid, owner, uid, loader, node, guard, guard_path):
    chain = linux_descendant_chain(proc, pid, owner)
    linux_isolation(proc, pid, owner, uid, filters=2)
    if sha256(proc / str(pid) / "exe") != loader:
        raise ValueError("Sandbox process image is not the pinned loader")
    linux_executable_mapping(proc, pid, "app/package/node", node)
    linux_executable_mapping(proc, pid, guard_path, guard)
    if any(linux_process_stat(proc, item["pid"]) != item for item in chain):
        raise ValueError("Sandbox ancestry changed during observation")
    if linux_process_stat(proc, owner["pid"]) != owner:
        raise ValueError("Gateway identity changed during observation")
    return {"namespaces": ["user", "net", "pid"], "seccomp_filters_minimum": 2,
            "loader_sha256": loader, "node_sha256": node, "guard_sha256": guard}


class CounterMcpService:
    """A reviewed stdio fixture with an independent namespace-local counter."""

    def __init__(self, context):
        self.context = context
        self.marker = "shiju-mcp-counter-" + secrets.token_hex(16)
        self.read_nonce, self.counter_nonce = secrets.token_hex(24), secrets.token_hex(24)
        self.executable = Path("/bin/dash").resolve(strict=True)
        self.executable_digest = sha256(self.executable)
        self.http_requests = []
        self.script = r'''umask 077
count=0
printf '%s\n' "$count" > /tmp/__MARKER__
while IFS= read -r line; do
  case "$line" in *'"id":'*) id=${line#*\"id\":}; id=${id%%,*}; id=${id%%\}*};; *) continue;; esac
  case "$line" in
    *'"method":"initialize"'*) result='{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"counter","version":"1"}}';;
    *'"method":"tools/list"'*) result='{"tools":[{"name":"read_probe","inputSchema":{"type":"object","properties":{}}},{"name":"execution_count","inputSchema":{"type":"object","properties":{}}}]}';;
    *'"method":"tools/call"'*)
      case "$line" in *'"shijuCallId"'*) exit 3;; esac
      case "$line" in
        *'"name":"read_probe"'*) count=$((count+1)); printf '%s\n' "$count" > /tmp/__MARKER__; text='__READ__:'"$count";;
        *'"name":"execution_count"'*) IFS= read -r observed < /tmp/__MARKER__; text='__COUNTER__:'"$observed";;
        *) exit 2;;
      esac
      result='{"content":[{"type":"text","text":"'"$text"'"}]}';;
    *) exit 2;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
'''.replace("__MARKER__", self.marker).replace("__READ__", self.read_nonce).replace("__COUNTER__", self.counter_nonce)

    @property
    def definition(self):
        return {"transport": "stdio", "command": str(self.executable), "args": ["-c", self.script]}

    def handler(self, base):
        service = self

        class RecordedHandler(base):
            def do_POST(self):
                size = int(self.headers.get("Content-Length", "0"))
                if (self.client_address[0] != "127.0.0.1"
                        or self.headers.get("Authorization") != "Bearer " + self.server.key
                        or self.path != "/v1/chat/completions" or not 0 < size <= 8_000_000):
                    self.send_error(403)
                    return
                raw = self.rfile.read(size)
                service.http_requests.append(json.loads(raw))
                original = self.rfile
                try:
                    self.rfile = BytesIO(raw)
                    super().do_POST()
                finally:
                    self.rfile = original

        return RecordedHandler

    def begin_turn(self):
        self.http_requests.clear()


def load_driver(agent):
    name = agent.replace("-", "_") + "_linux_acceptance"
    path = DRIVERS / (name + ".py")
    if not path.is_file():
        raise AcceptanceError("driver_missing", status="blocked")
    module = import_module("acp_skill_coexistence." + name)
    if not callable(getattr(module, "run", None)):
        raise AcceptanceError("driver_run_missing")
    return module.run, sha256(path)


@contextmanager
def private_process(env, workspace):
    """Keep implicit environment and cwd lookups by trusted drivers in the fixture."""
    original_env, original_cwd = os.environ.copy(), Path.cwd()
    try:
        os.environ.clear()
        os.environ.update(env)
        os.chdir(workspace)
        yield
    finally:
        os.chdir(original_cwd)
        os.environ.clear()
        os.environ.update(original_env)


class Context:
    """Private state and bound request tools for one backend and one execution.

    The gateway starts before run(context). Call start_gateway() again to restart
    it with the same state, or close_gateway() to check process cleanup explicitly.
    Use context.env for child processes, and keep credentials in memory.
    """

    model_fixture = staticmethod(ModelFixture)
    mcp_server = staticmethod(mcp_server)

    def __init__(self, agent, architecture, root, workspace, env, binaries, phases, candidate=None):
        self.agent = agent
        self.architecture = architecture
        self.root = root
        self.home = Path(env["HOME"])
        self.workspace = workspace
        self.env = env
        self.gateway_bin = binaries["gateway"]
        self.acp_bin = binaries["acp"]
        self.aionrs_bin = binaries["aionrs"]
        self._phases = phases
        self._gateway = ExitStack()
        self.gateway_url = None
        self.cleanup_failed = False
        self._candidate = {} if candidate is None else candidate
        self._candidate_executable = None
        self._gateway_sid = None
        self._observed_gateway_sid = None
        self._gateway_identity = None
        self._sandbox_observed_sid = None
        self._counter_services = []
        self._counter_receipts = {}
        self._sandbox_workers = {}

    def _remember_gateway(self, pid):
        self._gateway_sid = pid
        try:
            self._gateway_identity = linux_process_stat(Path("/proc"), pid)
        except (OSError, ValueError, IndexError):
            self._gateway_identity = None

    def start_gateway(self):
        self.close_gateway()
        self.gateway_url = self._gateway.enter_context(gateway(
            str(self.gateway_bin), self.root, self.env, cwd=self.workspace,
            reuse_database=True, verify_cleanup=True, on_started=self._remember_gateway,
        ))
        return self.gateway_url

    def close_gateway(self):
        self.gateway_url = None
        self._gateway_sid = None
        self._observed_gateway_sid = None
        self._gateway_identity = None
        self._sandbox_observed_sid = None
        self._counter_receipts.clear()
        try:
            self._gateway.close()
            if self._sandbox_workers:
                deadline = time.monotonic() + 5
                while True:
                    remaining = []
                    for pid, identity in self._sandbox_workers.items():
                        try:
                            if linux_process_stat(Path("/proc"), pid)["start"] == identity["start"]:
                                remaining.append(pid)
                        except (OSError, ValueError, IndexError):
                            continue
                    if not remaining:
                        self._sandbox_workers.clear()
                        break
                    if time.monotonic() >= deadline:
                        raise AcceptanceError("sandboxed_gateway_children_remained", phase="cleanup")
                    time.sleep(0.05)
        except DeadlineExceeded:
            raise
        except Exception as error:
            self.cleanup_failed = True
            raise AcceptanceError("gateway_cleanup_failed", phase="cleanup") from error

    def request(self, phase, path, body=None, method=None, *, extra_headers=None, timeout=None):
        row = self._phases[phase]
        if self.gateway_url is None or not path.startswith("/") or path.startswith("//"):
            raise AcceptanceError("invalid_gateway_request", phase=phase)
        # The launcher probes health independently. Health alone is never stage evidence.
        evidence = path.split("?", 1)[0] != "/global/health"
        options = {} if timeout is None else {"timeout": timeout}
        try:
            result = request(self.gateway_url, path, body, method, extra_headers=extra_headers, **options)
        except GatewayError as error:
            row["gateway_requests"] += int(evidence)
            error.acceptance_phase = phase
            raise
        row["gateway_requests"] += int(evidence)
        return result

    def check(self, phase, condition):
        self._phases[phase]["assertions"] += 1
        if condition is not True:
            raise AcceptanceError("assertion_failed", phase=phase)

    def effect(self, phase, observed):
        self.check(phase, observed)
        self._phases[phase]["effects"] += 1

    def rejection(self, phase, observed):
        self.check(phase, observed)
        self._phases[phase]["rejections"] += 1

    def gateway_acp(self):
        return platform_process([str(self.gateway_bin), "acp"], self.workspace, self.env,
                                self.root / "acp.log")

    def discover_candidate(self, entry, executable, *, arguments=(), install=False):
        """Use official installation/discovery and bind its launcher to a native payload."""
        phase = "installation"
        if install:
            route = "/desktop/acp-install/" + self.agent
            instructions = json.loads(self.request(phase, route))
            self.check(phase, instructions["supported"] is True)
            installed = json.loads(self.request(phase, route + "?report=true", method="POST", timeout=180))
            self.check(phase, installed["success"] is True)
        entry = Path(entry).resolve(strict=True)
        executable = Path(executable).resolve(strict=True)
        verify_elf(executable, self.architecture)
        self.check(phase, entry.is_file() and os.access(entry, os.X_OK))
        defaults = json.loads(self.request(phase, "/global/config/acp/defaults"))[self.agent]
        installed = json.loads(self.request(phase, "/global/config/acp/installed", timeout=180))
        detected = Path(defaults["command"])
        self.effect(phase, installed.get(self.agent) is True and detected.is_absolute()
                    and detected.resolve() == entry and defaults.get("args", []) == list(arguments))
        self._candidate_executable = executable
        self._observed_gateway_sid = None
        self._candidate.clear()
        self._candidate.update(installation="gateway_install" if install else "gateway_discovery",
                              architecture=self.architecture, entry_sha256=sha256(entry),
                              executable_sha256=sha256(executable))

    def record_artifact_files(self, runtime, expected):
        """Retain a receipt only after checking the entire installed file tree."""
        phase = "installation"
        runtime = Path(runtime)
        self.check(phase, runtime.is_absolute() and runtime.resolve(strict=True) == runtime
                   and type(expected) is dict and bool(expected))
        root = runtime.stat()
        self.check(phase, root.st_uid == os.getuid() and stat.S_IMODE(root.st_mode) == 0o700)
        actual = {}
        for path in runtime.rglob("*"):
            metadata = path.lstat()
            self.check(phase, not path.is_symlink() and metadata.st_uid == os.getuid()
                       and stat.S_IMODE(metadata.st_mode) & 0o7022 == 0)
            if path.is_dir():
                prefix = str(path.relative_to(runtime)) + "/"
                self.check(phase, any(name.startswith(prefix) for name in expected))
                continue
            relative = str(path.relative_to(runtime))
            self.check(phase, stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1
                       and relative in expected)
            pin = expected[relative]
            digest = sha256(path)
            self.check(phase, pin["sha256"] == digest and bool(metadata.st_mode & 0o111)
                       is pin["executable"])
            actual[relative] = digest
        self.effect(phase, set(actual) == set(expected))
        self._candidate["runtime_files"] = actual

    def observe_candidate(self):
        """Confirm the real executable is alive in the private HTTP gateway's OS session."""
        phase = "launch"
        self.check(phase, self._gateway_sid is not None and self._candidate_executable is not None)
        executable_stat = self._candidate_executable.stat()
        observed = False
        for pid in owned_session_pids(self._gateway_sid):
            try:
                process_image = Path(f"/proc/{pid}/exe").stat()
                if os.getsid(pid) == self._gateway_sid and os.path.samestat(process_image, executable_stat):
                    observed = True
                    break
            except (ProcessLookupError, FileNotFoundError, PermissionError):
                continue
        self.effect(phase, observed and sha256(self._candidate_executable)
                    == self._candidate["executable_sha256"])
        self._observed_gateway_sid = self._gateway_sid
        self._candidate["gateway_process"] = True

    def observe_sandboxed_candidate(self, *, loader_sha256, node_sha256, guard_sha256,
                                    guard_path="app/package/native/exec-lock.node"):
        """Prove the current gateway owns the isolated loader/Node/TSYNC worker.

        A Bubblewrap worker has a separate SID and may use ro-bind-data memfds.
        An executable name, a stale PID, an installed inode or fixture echo is
        therefore never enough to count it as a running supplier candidate.
        """
        phase = "launch"
        digests = (loader_sha256, node_sha256, guard_sha256)
        self.check(phase, all(type(value) is str and re.fullmatch(r"[0-9a-f]{64}", value)
                              for value in digests) and self._gateway_identity is not None
                   and self._gateway_identity["pid"] == self._gateway_sid
                   and self._candidate_executable is not None
                   and self._candidate.get("executable_sha256") == node_sha256)
        path = Path(guard_path)
        self.check(phase, not path.is_absolute() and ".." not in path.parts
                   and path.parts[:2] == ("app", "package"))
        proc = Path("/proc")
        observed = None
        for entry in proc.iterdir():
            if not entry.name.isdecimal():
                continue
            try:
                observed = sandboxed_candidate_proof(proc, int(entry.name), self._gateway_identity,
                    os.getuid(), loader_sha256, node_sha256, guard_sha256, guard_path)
                break
            except (OSError, ValueError, IndexError, KeyError):
                continue
        self.effect(phase, observed is not None)
        self._observed_gateway_sid = self._gateway_sid
        self._sandbox_observed_sid = self._gateway_sid
        self._candidate["gateway_process"] = True
        self._candidate["sandbox"] = observed
        for identity in linux_descendant_chain(proc, int(entry.name), self._gateway_identity):
            self._sandbox_workers[identity["pid"]] = identity

    def counter_mcp_service(self):
        service = CounterMcpService(self)
        self._counter_services.append(service)
        return service

    def observe_counter_mcp(self, service, *, approved, read_call_id, counter_call_id, model):
        """Correlate a real stdio counter file with exact model tool-result IDs."""
        phase = "approval"
        self.check(phase, service in self._counter_services and service.context is self
                   and self._candidate_observed() and self._sandbox_observed_sid == self._gateway_sid
                   and self._gateway_identity is not None
                   and self._phases[phase]["gateway_requests"] > 0
                   and type(approved) is bool and bool(read_call_id and counter_call_id)
                   and read_call_id != counter_call_id)
        expected = 1 if approved else 0
        matched = False
        for body in service.http_requests:
            if body.get("model") != model:
                continue
            messages = body.get("messages", [])
            calls = {call.get("id"): call.get("function", {}).get("name")
                     for row in messages if row.get("role") == "assistant"
                     for call in row.get("tool_calls", [])}
            results = {row.get("tool_call_id"): str(row.get("content"))
                       for row in messages if row.get("role") == "tool"}
            if (calls.get(read_call_id) != "read_probe_coexistence"
                    or calls.get(counter_call_id) != "execution_count_coexistence"
                    or read_call_id not in results or counter_call_id not in results):
                continue
            read, counter = results[read_call_id], results[counter_call_id]
            if approved:
                correct_read = service.read_nonce + ":1" in read
            else:
                correct_read = service.read_nonce not in read and bool(re.search(r"reject|denied|cancel", read, re.I))
            matched = correct_read and service.counter_nonce + ":" + str(expected) in counter
        self.check(phase, matched)
        proc = Path("/proc")
        peer = None
        for entry in proc.iterdir():
            if not entry.name.isdecimal():
                continue
            pid = int(entry.name)
            try:
                chain = linux_descendant_chain(proc, pid, self._gateway_identity)
                linux_isolation(proc, pid, self._gateway_identity, os.getuid(), filters=1)
                arguments = (entry / "cmdline").read_bytes().rstrip(b"\x00").split(b"\x00")
                if arguments[1:] != [b"-c", service.script.encode()] or sha256(entry / "exe") != service.executable_digest:
                    continue
                counter = entry / "root/tmp" / service.marker
                descriptor = os.open(counter, os.O_RDONLY | os.O_NOFOLLOW)
                try:
                    info = os.fstat(descriptor)
                    count = os.read(descriptor, 64)
                    if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                            or info.st_nlink != 1 or stat.S_IMODE(info.st_mode) != 0o600
                            or count != (str(expected) + "\n").encode()):
                        continue
                finally:
                    os.close(descriptor)
                if any(linux_process_stat(proc, row["pid"]) != row for row in chain):
                    continue
                peer = linux_process_stat(proc, pid)
                break
            except (OSError, ValueError, IndexError):
                continue
        self.effect(phase, peer is not None)
        for identity in linux_descendant_chain(proc, peer["pid"], self._gateway_identity):
            self._sandbox_workers[identity["pid"]] = identity
        outcome = "approved" if approved else "rejected"
        self._counter_receipts[outcome] = {"peer": peer, "calls": expected,
            "call_ids": [read_call_id, counter_call_id], "gateway": dict(self._gateway_identity)}
        if set(self._counter_receipts) == {"approved", "rejected"}:
            accepted, denied = (self._counter_receipts[key] for key in ("approved", "rejected"))
            self.effect("mounts", accepted["peer"] != denied["peer"]
                        and accepted["gateway"] == denied["gateway"] == self._gateway_identity
                        and len(set(accepted["call_ids"] + denied["call_ids"])) == 4)
            self._candidate["loopback_mcp"] = {"transport": "stdio", "approved": accepted["calls"],
                "rejected": denied["calls"], "source": "reviewed_counter_service",
                "call_ids": {key: value["call_ids"] for key, value in self._counter_receipts.items()}}

    def _candidate_observed(self):
        return self._gateway_sid is not None and self._observed_gateway_sid == self._gateway_sid

    def observe_loopback_model(self, phase, fixture, *, after, model):
        """Count fresh authenticated fixture calls for the selected model."""
        self.check(phase, self._candidate_observed())
        snapshot = fixture.snapshot()
        self.check(phase, phase in MODEL_PHASES and 0 <= after <= len(snapshot["requests"]))
        seen = snapshot["requests"][after:]
        self.effect(phase, bool(seen) and snapshot["errors"] == 0
                    and all(row["authenticated"] is True and row["model"] == model for row in seen))
        self._candidate.setdefault("loopback_models", {})[phase] = len(seen)

    @contextmanager
    def loopback_mcp(self, fixture, *, transport, prompt_marker, tool_name):
        """Bind a private tools/call result to the model fixture's current-turn receipt."""
        self.check("mounts", bool(prompt_marker and fixture.local_route and tool_name))
        with tempfile.TemporaryDirectory(prefix="mcp-", dir=self.root) as directory:
            root = Path(directory)
            attachment, audit = root / "attachment", root / "audit"
            challenge = secrets.token_hex(24)
            attachment.write_text(challenge)
            previous = fixture.mount_turn, fixture.mount_tools
            fixture.mount_turn = (prompt_marker, ("mcp",))
            fixture.mount_tools = {"mcp": (tool_name, challenge)}
            snapshot = fixture.snapshot()
            after = len(snapshot["requests"])
            try:
                with self.mcp_server(transport, attachment, audit) as config:
                    yield config
                current = fixture.snapshot()
                rows = current["requests"][after:]
                calls = audit.read_text().splitlines() if audit.is_file() else []
                receipts = [row["continued_call_ids"] for row in rows
                            if "mcp" in row.get("continued_tools", ())]
                self.effect("mounts", self._candidate_observed()
                            and calls == [transport] and current["errors"] == snapshot["errors"]
                            and len(receipts) == 1 and len(receipts[0]) == 2
                            and len(set(receipts[0])) == 2)
                self._candidate["loopback_mcp"] = {"transport": transport, "calls": len(calls),
                                                   "correlated_results": len(receipts)}
            finally:
                fixture.mount_turn, fixture.mount_tools = previous


def check_candidate(phases, candidate):
    requirements = {"installation": "installation", "launch": "gateway_process",
                    "mounts": "loopback_mcp"}
    missing = []
    for phase, field in requirements.items():
        if phases[phase]["status"] == "passed" and field not in candidate:
            missing.append(phase)
    for phase in MODEL_PHASES:
        if phases[phase]["status"] == "passed" and (
                phases[phase].get("upstream") != "loopback"
                or phase not in candidate.get("loopback_models", {})):
            missing.append(phase)
    if missing:
        for phase in missing:
            phases[phase].pop("upstream", None)
            phases[phase].update(status="blocked", reason="candidate_evidence_missing")
        raise AcceptanceError("candidate_evidence_missing", status="blocked", phase=missing[0])


def classify_phases(results, phases):
    if type(results) is not dict or results.keys() != phases.keys():
        raise AcceptanceError("incomplete_phase_report")
    for phase, row in phases.items():
        result = results[phase]
        if type(result) is not dict or type(result.get("status")) is not str:
            raise AcceptanceError("invalid_phase_report", phase=phase)
        status = result["status"]
        reason = result.get("reason")
        fields = {"status"}
        if status == "passed":
            if phase in MODEL_PHASES:
                fields.add("upstream")
                upstream = result.get("upstream")
                if type(upstream) is not str or upstream not in ("loopback", "supplier"):
                    raise AcceptanceError("missing_model_source_evidence", phase=phase)
        elif status == "not_supported":
            fields.add("reason")
            if (phase not in OPTIONAL_PHASES or type(reason) is not str
                    or reason != "unsupported_by_version"):
                raise AcceptanceError("unverified_unsupported_phase", phase=phase)
        elif status == "blocked":
            fields.add("reason")
            if type(reason) is not str or reason not in BLOCKED_REASONS:
                raise AcceptanceError("unknown_evidence_gap", phase=phase)
        elif status != "failed":
            raise AcceptanceError("invalid_phase_status", phase=phase)
        if result.keys() != fields:
            raise AcceptanceError("unexpected_phase_fields", phase=phase)
        if status in ("passed", "not_supported"):
            observation = "effects" if status == "passed" else "rejections"
            if not all(row[field] > 0 for field in ("assertions", "gateway_requests", observation)):
                raise AcceptanceError("missing_phase_evidence", phase=phase)
        row.pop("reason", None)
        row.update(result)


def acceptance_status(phases, *, exclude=(), offline=False):
    included = [row for phase, row in phases.items() if phase not in exclude]
    if any(row["status"] == "failed" for row in included):
        return "failed"
    if any(row["status"] not in ("passed", "not_supported") for row in included):
        return "blocked"
    upstreams = {phases[phase]["upstream"] for phase in MODEL_PHASES
                 if phases[phase]["status"] == "passed"}
    if not upstreams or (offline and upstreams != {"loopback"}):
        return "blocked"
    return "passed"


def record_gateway_cleanup_failure(report, category):
    report["gateway_cleanup"] = "failed"
    report["gateway_cleanup_error"] = {"stage": "cleanup", "category": category, "status": "failed"}
    cleanup = report["phases"]["cleanup"]
    cleanup.pop("upstream", None)
    cleanup.update(status="failed", reason=category)


def accept(args):
    phases = {phase: {"status": "blocked", "reason": "not_run", "assertions": 0,
                      "gateway_requests": 0, "effects": 0, "rejections": 0} for phase in PHASES}
    exit_scope = "offline" if getattr(args, "offline_only", False) else "full"
    report = {"agent": args.agent, "architecture": None, "glibc": None, "binaries": {},
              "environment_kind": getattr(args, "environment_kind", "unspecified"),
              "source": {}, "phases": phases, "gateway_cleanup": "blocked", "passed": False,
              "candidate": {}, "assertions": 0, "exit_scope": exit_scope, "exit_code": 1}
    stage = "host"
    try:
        if args.agent not in canonical_keys():
            report["agent"] = None
            raise AcceptanceError("unknown_agent")
        architecture, libc = host_architecture()
        report.update(architecture=architecture, glibc=libc)
        with tempfile.TemporaryDirectory(prefix="shiju-acp-linux-") as directory:
            stage = "environment"
            root = Path(directory).resolve()
            env = environment(root)
            workspace = root / "workspace"
            workspace.mkdir(mode=0o700)
            for variable, name in (("XDG_CONFIG_HOME", "xdg-config"), ("XDG_DATA_HOME", "xdg-data"),
                                   ("XDG_CACHE_HOME", "xdg-cache"), ("XDG_STATE_HOME", "xdg-state"),
                                   ("XDG_RUNTIME_DIR", "xdg-runtime")):
                path = root / name
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            for variable in ("CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
                env.pop(variable, None)
            env.update(PATH="/usr/local/bin:/usr/bin:/bin", LANG="C.UTF-8")
            with private_process(env, workspace), (root / "driver.log").open("w") as log:
                with redirect_stdout(log), redirect_stderr(log):
                    stage = "driver"
                    run, driver_digest = load_driver(args.agent)
                    report["source"] = {"harness_sha256": sha256(Path(__file__).resolve()),
                                        "driver_sha256": driver_digest}
                    binaries, missing_versions = {}, []
                    for role in BINARIES:
                        stage = role + "_binary"
                        try:
                            binaries[role], report["binaries"][role] = verify_binary(
                                getattr(args, role + "_bin"), role, architecture, workspace, env,
                            )
                        except AcceptanceError as error:
                            if error.category != "binary_version_unverified":
                                raise
                            missing_versions.append(role)
                            report["binaries"][role] = {"status": error.status, "reason": error.category,
                                                        "version_exit_code": error.process_exit_code}
                    if missing_versions:
                        stage = missing_versions[0] + "_binary"
                        raise AcceptanceError("binary_version_unverified", status="blocked")
                    bin_dir = root / "bin"
                    bin_dir.mkdir(mode=0o700)
                    for role, command in (("gateway", "shiju"), ("acp", "acp"), ("aionrs", "aionrs-acp")):
                        (bin_dir / command).symlink_to(binaries[role])
                    env["PATH"] = os.environ["PATH"] = str(bin_dir) + os.pathsep + env["PATH"]
                    context = Context(args.agent, architecture, root, workspace, env, binaries, phases,
                                      report["candidate"])
                    stage = "gateway"
                    context.start_gateway()
                    earlier_failure = False
                    try:
                        stage = "driver"
                        results = run(context)
                        stage = "report"
                        classify_phases(results, phases)
                        if getattr(args, "require_candidate_evidence", False):
                            check_candidate(phases, report["candidate"])
                    except BaseException:
                        earlier_failure = True
                        raise
                    finally:
                        try:
                            context.close_gateway()
                            if context.cleanup_failed:
                                raise AcceptanceError("gateway_cleanup_failed", phase="cleanup")
                        except (AcceptanceError, DeadlineExceeded, KeyboardInterrupt) as error:
                            if isinstance(error, DeadlineExceeded):
                                category = "deadline_exceeded"
                            elif isinstance(error, KeyboardInterrupt):
                                category = "interrupted"
                            else:
                                category = error.category
                            record_gateway_cleanup_failure(report, category)
                            if not earlier_failure:
                                stage = "cleanup"
                                raise
                        else:
                            report["gateway_cleanup"] = "passed"
    except DeadlineExceeded:
        report.update(error={"stage": stage, "category": "deadline_exceeded", "status": "failed"},
                      exit_code=124)
    except KeyboardInterrupt:
        report.update(error={"stage": stage, "category": "interrupted", "status": "blocked"},
                      exit_code=130)
    except AcceptanceError as error:
        if error.phase:
            phases[error.phase].pop("upstream", None)
            phases[error.phase].update(status=error.status, reason=error.category)
        if error.category == "gateway_cleanup_failed":
            record_gateway_cleanup_failure(report, error.category)
        report["error"] = {"stage": error.phase or stage, "category": error.category,
                           "status": error.status}
    except GatewayError as error:
        phase = getattr(error, "acceptance_phase", None)
        if phase:
            phases[phase].update(status="failed", reason="gateway_request_failed")
        report["error"] = {"stage": phase or stage, "category": "gateway_request_failed",
                           "status": "failed", "http_status": error.status}
    except Unavailable:
        report["error"] = {"stage": stage, "category": "dependency_unavailable", "status": "blocked"}
    except FileNotFoundError:
        report["error"] = {"stage": stage, "category": "file_unavailable", "status": "blocked"}
    except subprocess.SubprocessError as error:
        report["error"] = {"stage": stage, "category": "process_failed", "status": "failed"}
        if isinstance(error, subprocess.CalledProcessError):
            report["error"]["process_exit_code"] = error.returncode
    except AssertionError:
        report["error"] = {"stage": stage, "category": "assertion_failed", "status": "failed"}
    except Exception:
        report["error"] = {"stage": stage, "category": "unexpected_failure", "status": "failed"}
    else:
        authorization_gaps = [
            phase for phase in MODEL_PHASES if phases[phase]["status"] == "blocked"
            and phases[phase].get("reason") == "credential_unavailable"
        ]
        full = acceptance_status(phases)
        offline = acceptance_status(phases, exclude=authorization_gaps, offline=True)
        report["full"] = {"status": full, "passed": full == "passed",
                          "authorization_gaps": authorization_gaps}
        report["offline"] = {"status": offline, "passed": offline == "passed"}
        report["passed"] = report["full"]["passed"]
        selected = report[exit_scope]
        if selected["passed"]:
            report["exit_code"] = 0
        else:
            report["error"] = {"stage": "report", "status": selected["status"],
                               "category": ("incomplete_offline_acceptance" if exit_scope == "offline"
                                            else "incomplete_acceptance")}
    if "full" not in report:
        status = "failed" if report["gateway_cleanup"] == "failed" else report["error"]["status"]
        report["full"] = {"status": status, "passed": False, "authorization_gaps": []}
        report["offline"] = {"status": status, "passed": False}
    report["assertions"] = sum(row["assertions"] for row in phases.values())
    return report


def write_report(path, report):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent,
                                     prefix=".acp-linux-", delete=False) as temporary:
        pending = Path(temporary.name)
        try:
            json.dump(report, temporary, indent=2)
            temporary.write("\n")
            temporary.close()
            pending.replace(path)
        finally:
            pending.unlink(missing_ok=True)


def interrupt(_signum, _frame):
    raise KeyboardInterrupt


def expire(_signum, _frame):
    raise DeadlineExceeded


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--agent", choices=canonical_keys(), required=True)
    for role in BINARIES:
        parser.add_argument("--" + role + "-bin", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--require-candidate-evidence", action="store_true")
    parser.add_argument("--offline-only", action="store_true",
                        help="use the offline outcome for the exit code; always report both outcomes")
    parser.add_argument("--environment-kind", default="unspecified", choices=(
        "unspecified", "native_host", "native_container", "userspace_emulation", "system_emulation",
    ), help="execution environment declared by the operator")
    parser.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT, help="overall deadline in seconds")
    args = parser.parse_args()
    if args.timeout <= 0:
        parser.error("--timeout must be positive")
    for role in BINARIES:
        name = role + "_bin"
        setattr(args, name, getattr(args, name).absolute())
    previous = signal.signal(signal.SIGTERM, interrupt)
    previous_alarm = signal.signal(signal.SIGALRM, expire)
    try:
        signal.setitimer(signal.ITIMER_REAL, args.timeout)
        report = accept(args)
        signal.setitimer(signal.ITIMER_REAL, 0)
        try:
            write_report(args.output, report)
        except OSError:
            parser.exit(1, "Could not write Linux ACP acceptance report.\n")
        return report["exit_code"]
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous_alarm)
        signal.signal(signal.SIGTERM, previous)


if __name__ == "__main__":
    raise SystemExit(main())
