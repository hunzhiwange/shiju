#!/usr/bin/env python3
"""Run one reviewed ACP probe against a private native Windows gateway."""
import argparse
from contextlib import closing, contextmanager, redirect_stderr, redirect_stdout
import csv
import hashlib
import importlib.util
import ipaddress
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import sqlite3
import struct
import subprocess
import sys
import threading
import time
from urllib.error import HTTPError, URLError
from urllib.parse import quote, urlencode, urlsplit
from urllib.request import HTTPRedirectHandler, ProxyHandler, Request, build_opener

from acp_mount_integration import rpc as mcp_rpc
from acp_skill_coexistence import correlated_result, verify_turn
from system_config_fixture import seed_system_config
from verify_acp_skill_coexistence import SseMcpHandler, model_server

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "crates/libs/acp-agent-registry/src/agent_registry.rs"
PROBES = ROOT / "scripts/acp_windows"
PHASES = ("baseline", "mounted", "removed", "rejected")
MCP_TRANSPORTS = ("sse", "stdio", "http")
MACHINES = {0x8664: "x64", 0xAA64: "arm64"}
MODEL_SOURCES = ("cli_local", "session_model")
VERSION = r"\d{1,8}\.\d{1,8}\.\d{1,8}(?:[-+][A-Za-z0-9.-]{1,48})?"
AUTH_SCOPE = {"X-Platform-ID": "10000", "X-Company-ID": "100000000"}
STARTUP = re.compile(rb"^VibeWindow Gateway listening on http://127\.0\.0\.1:(\d{1,5})\r?$", re.M)


class Failure(Exception):
    def __init__(self, category):
        safe = isinstance(category, str) and re.fullmatch(r"[a-z][a-z0-9_]{0,79}", category)
        super().__init__(category if safe else "probe_failure")


def check(condition, category):
    if not condition:
        raise Failure(category)


def canonical_keys():
    source = REGISTRY.read_text(encoding="utf-8")
    definitions = source.split("const BUILT_IN_AGENT_DEFINITIONS:", 1)[1].split("\n];", 1)[0]
    names = re.findall(r'^\s*name: ("[a-z0-9-]+"|[A-Z0-9_]+),$', definitions, re.M)
    keys = []
    for name in names:
        if not name.startswith('"'):
            name, = re.findall(rf'\bconst {name}: &str = ("[a-z0-9-]+");', source)
        keys.append(name.strip('"'))
    check(len(keys) == len(set(keys)) == definitions.count("BuiltInAgentDefinition {")
          and keys, "invalid_registry")
    return sorted(keys)


def sha256(path):
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        return digest.hexdigest()


def load_probe(agent):
    check(agent in canonical_keys(), "unknown_agent")
    path = PROBES / (agent.replace("-", "_") + ".py")
    check(path.is_file(), "probe_missing")
    check(path.resolve() == path and not linked(PROBES) and not linked(path), "linked_probe")
    spec = importlib.util.spec_from_file_location("acp_windows." + path.stem, path)
    module = importlib.util.module_from_spec(spec)
    source = path.read_bytes()
    sys.modules[spec.name] = module
    try:
        exec(compile(source, str(path), "exec"), module.__dict__)
        check(getattr(module, "AGENT", None) == agent and callable(getattr(module, "run", None)),
              "invalid_probe")
    except BaseException:
        sys.modules.pop(spec.name, None)
        raise
    return module.run, hashlib.sha256(source).hexdigest()


def linked(path):
    from stat import FILE_ATTRIBUTE_REPARSE_POINT

    attrs = getattr(path.lstat(), "st_file_attributes", 0)
    return path.is_symlink() or bool(attrs & FILE_ATTRIBUTE_REPARSE_POINT)


def pe_architecture(path):
    with path.open("rb") as stream:
        dos = stream.read(64)
        check(len(dos) == 64 and dos[:2] == b"MZ", "invalid_pe")
        offset = struct.unpack_from("<I", dos, 60)[0]
        check(offset >= 64, "invalid_pe")
        stream.seek(offset)
        header = stream.read(26)
    check(len(header) == 26 and header[:4] == b"PE\0\0", "invalid_pe")
    machine, = struct.unpack_from("<H", header, 4)
    optional_size, flags, magic = struct.unpack_from("<HHH", header, 20)
    check(optional_size >= 112 and flags & 2 and not flags & 0x2000 and magic == 0x20B,
          "invalid_pe")
    return MACHINES.get(machine)


def native_architecture(handle):
    from cargo_slot import C, W, require_win, win_api

    query = win_api("IsWow64Process2", W.BOOL, W.HANDLE, C.POINTER(W.USHORT), C.POINTER(W.USHORT))
    process, host = W.USHORT(), W.USHORT()
    require_win(query(handle, C.byref(process), C.byref(host)))
    check(process.value == 0 and host.value in MACHINES, "process_not_native")
    return MACHINES[host.value]


def host_architecture():
    check(os.name == "nt" and sys.getwindowsversion().build >= 22000, "requires_windows_11")
    from cargo_slot import _winapi

    return native_architecture(_winapi.GetCurrentProcess())


def create_private_root(parent):
    from cargo_slot import C, W, require_win, win_api

    check(parent.is_absolute() and parent.is_dir() and parent == parent.resolve()
          and not linked(parent), "invalid_private_parent")
    # The owner-only, inheritable DACL is installed atomically at creation.
    system_root = Path(os.environ["SystemRoot"])
    identity = subprocess.run([str(system_root / "System32/whoami.exe"), "/user", "/fo", "csv", "/nh"],
                              capture_output=True, check=True, timeout=5).stdout
    sid = next(csv.reader(identity.decode("ascii", errors="replace").splitlines()))[-1]
    check(re.fullmatch(r"S-1(?:-\d+)+", sid), "invalid_user_sid")
    convert = C.WinDLL("advapi32", use_last_error=True).ConvertStringSecurityDescriptorToSecurityDescriptorW
    convert.argtypes = [W.LPCWSTR, W.DWORD, C.POINTER(W.LPVOID), W.LPVOID]
    convert.restype = W.BOOL
    create = win_api("CreateDirectoryW", W.BOOL, W.LPCWSTR, W.LPVOID)
    free = win_api("LocalFree", W.HLOCAL, W.HLOCAL)

    class SecurityAttributes(C.Structure):
        _fields_ = [("length", W.DWORD), ("descriptor", W.LPVOID), ("inheritable", W.BOOL)]

    descriptor = W.LPVOID()
    require_win(convert(f"O:{sid}D:P(A;OICI;FA;;;{sid})", 1, C.byref(descriptor), None))
    try:
        root = parent / ("shiju-acp-windows-" + secrets.token_hex(12))
        attributes = SecurityAttributes(C.sizeof(SecurityAttributes), descriptor, False)
        require_win(create(str(root), C.byref(attributes)))
        return root
    finally:
        free(descriptor)


def private_environment(root):
    env = {key: os.environ[key] for key in ("SystemRoot", "WINDIR", "PATH", "PATHEXT", "COMSPEC")
           if key in os.environ}
    home = root / "home"
    for key, directory in (
        ("HOME", home), ("USERPROFILE", home), ("APPDATA", home / "roaming"),
        ("LOCALAPPDATA", home / "local"), ("TEMP", root / "tmp"), ("TMP", root / "tmp"),
        ("TMPDIR", root / "tmp"), ("VIBEWINDOW_TEST_ROOT", home),
    ):
        directory.mkdir(parents=True, exist_ok=True)
        env[key] = str(directory)
    return env


def seed_gateway(home, workspace, token):
    store = ROOT / "crates/libs/secret-store/src/gateway_skey_store.rs"
    schema = store.read_text(encoding="utf-8").split('const GATEWAY_SKEYS_SCHEMA: &str = r#"', 1)[1]
    schema = schema.split('"#;', 1)[0]
    for config in (".shiju-harness", ".shiju-harness-dev"):
        db = home / config / "database/vibe-window.sqlite3"
        db.parent.mkdir(parents=True)
        with closing(sqlite3.connect(db)) as connection, connection:
            seed_system_config(connection, {"gateway": {"auth_enabled": True},
                                            "tunnel": {"provider": "none"},
                                            "workspace_dir": str(workspace)})
            connection.executescript(schema)
            connection.execute(
                """INSERT INTO gateway_skeys
                   (platform_id, company_id, skey_hash, name, enabled, created_at_ms, updated_at_ms)
                   VALUES (?, ?, ?, 'private-fixture', 1, 1, 1)""",
                (*AUTH_SCOPE.values(), hashlib.sha256(token.encode()).hexdigest()),
            )


def start_windows_process(job, info, command, cwd, env, output):
    """Attach to the job during CreateProcess and inherit only private streams."""
    import cargo_slot as win

    C, W, api = win.C, win.W, win._winapi
    size = win.SIZE_T()
    if (win.init_attributes(None, 2, 0, C.byref(size))
            or C.get_last_error() != win.ERROR_INSUFFICIENT_BUFFER):
        raise Failure("process_attributes_failed")
    attributes = C.create_string_buffer(size.value)
    win.require_win(win.init_attributes(attributes, 2, 0, C.byref(size)))
    try:
        with open(os.devnull, "rb") as stdin:
            current = api.GetCurrentProcess()
            handles = []
            try:
                for stream in (stdin, output):
                    handles.append(api.DuplicateHandle(
                        current, win.msvcrt.get_osfhandle(stream.fileno()), current, 0, True,
                        api.DUPLICATE_SAME_ACCESS))
                inherited = (W.HANDLE * 2)(*handles)
                jobs = (W.HANDLE * 1)(job)
                for kind, value in ((win.PROC_THREAD_ATTRIBUTE_HANDLE_LIST, inherited),
                                    (win.PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs)):
                    win.require_win(win.update_attribute(attributes, 0, kind, value,
                                                         C.sizeof(value), None, None))
                startup = win.StartupInfoEx()
                startup.startup.size = C.sizeof(startup)
                startup.startup.flags = api.STARTF_USESTDHANDLES
                startup.startup.stdin = handles[0]
                startup.startup.stdout = startup.startup.stderr = handles[1]
                startup.attributes = C.addressof(attributes)
                args = C.create_unicode_buffer(subprocess.list2cmdline(command))
                block = C.create_unicode_buffer(
                    "\0".join(f"{key}={env[key]}" for key in sorted(env, key=str.upper)) + "\0")
                flags = (win.EXTENDED_STARTUPINFO_PRESENT | win.CREATE_UNICODE_ENVIRONMENT
                         | subprocess.CREATE_NO_WINDOW)
                win.require_win(win.create_process(command[0], args, None, None, True, flags,
                                                       block, str(cwd), C.byref(startup), C.byref(info)))
            finally:
                for handle in handles:
                    api.CloseHandle(handle)
    finally:
        win.delete_attributes(attributes)


@contextmanager
def native_process(command, cwd, env, log, receipt):
    import cargo_slot as win

    C, api = win.C, win._winapi
    job = win.require_win(win.create_job(None, None))
    info = win.ProcessInfo()
    failure = False
    try:
        limits = win.JobExtendedLimits()
        limits.basic.flags = win.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        win.require_win(win.set_job(job, win.JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                                    C.byref(limits), C.sizeof(limits)))
        with log.open("xb") as output:
            start_windows_process(job, info, command, cwd, env, output)
        yield win.WindowsChild(info, command, lambda: None), job
    except BaseException:
        failure = True
        raise
    finally:
        try:
            if info.process:
                try:
                    child = win.WindowsChild(info, command, lambda: None)
                    status = child.poll()
                    receipt["job_terminated"] = status is None
                    if status is not None:
                        receipt["exit_before_cleanup"] = status
                    win.windows_drain_job(job, 8)
                    receipt["process_exit_code"] = child.wait(timeout=2)
                    receipt["remaining_processes"] = 0
                finally:
                    api.CloseHandle(info.thread)
                    api.CloseHandle(info.process)
        except Exception:
            receipt["cleanup_failed"] = True
            if not failure:
                raise Failure("process_cleanup_failed") from None
        finally:
            api.CloseHandle(job)


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


class AuditedMcpHandler(SseMcpHandler):
    def do_GET(self):
        if self.server.transport == "http":
            if self.authorized():
                self.reply(405)
        else:
            super().do_GET()

    def do_POST(self):
        if not self.authorized():
            return
        try:
            size = int(self.headers["Content-Length"])
            if not 0 < size <= 65536:
                raise ValueError
            request = json.loads(self.rfile.read(size))
            if not isinstance(request, dict):
                raise ValueError
            if request.get("method") == "tools/call":
                with self.server.attempts.open("a", encoding="ascii") as audit:
                    audit.write(self.server.transport + "\n")
            if self.server.transport == "http":
                if self.path != "/mcp":
                    self.reply(404)
                    return
                response = mcp_rpc(request, self.server.attachment, self.server.audit, "http")
                self.reply(200 if response is not None else 202, response)
                return
            channel = self.server.channels.get(self.path.removeprefix("/messages/"))
            if not self.path.startswith("/messages/") or channel is None:
                self.reply(404)
                return
            response = mcp_rpc(request, self.server.attachment, self.server.audit, "sse")
        except (AssertionError, KeyError, TypeError, ValueError):
            self.reply(400)
            return
        if response is not None:
            channel.put(response)
        self.reply(202)


@contextmanager
def readonly_mcp(attachment, attempts, transport):
    success = attempts.with_suffix(".success.log")
    if transport == "stdio":
        python = Path(sys.executable).resolve(strict=True)
        check(pe_architecture(python) == host_architecture(), "mcp_stdio_architecture_mismatch")
        yield {"name": "coexistence", "command": str(python),
               "args": [str(ROOT / "scripts/acp_mount_integration.py"), "--mcp-stdio",
                        str(attachment), str(success), str(attempts)], "env": []}
        return
    key = secrets.token_hex(24)
    with model_server(AuditedMcpHandler, key) as server:
        server.attachment = attachment
        server.attempts = attempts
        server.audit = success
        server.transport = transport
        server.channels = {}
        server.stopping = threading.Event()
        try:
            endpoint = "sse" if transport == "sse" else "mcp"
            yield {"name": "coexistence", "type": transport,
                   "url": f"http://127.0.0.1:{server.server_port}/{endpoint}",
                   "headers": [{"name": "Authorization", "value": "Bearer " + key}]}
        finally:
            server.stopping.set()


def http_body(url, route, token, body=None, method=None, *, sse=False, timeout=30):
    parsed = urlsplit(route)
    check(route.startswith("/") and not route.startswith("//")
          and not parsed.scheme and not parsed.netloc and not parsed.fragment, "invalid_gateway_route")
    headers = {**AUTH_SCOPE, "Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    data = None if body is None else json.dumps(body).encode()
    opener = build_opener(ProxyHandler({}), NoRedirect())
    with opener.open(Request(url + route, data, headers, method=method), timeout=timeout) as response:
        if sse:
            check(response.headers.get_content_type() == "text/event-stream", "invalid_sse_content_type")
        payload = response.read(2_000_001)
    check(len(payload) <= 2_000_000, "gateway_response_too_large")
    return payload.decode("utf-8")


def wait_gateway(child, log, token):
    deadline = time.monotonic() + 45
    while time.monotonic() < deadline:
        check(child.poll() is None, "gateway_startup_exit")
        match = STARTUP.search(log.read_bytes())
        if match:
            port = int(match[1])
            check(0 < port <= 65535, "invalid_gateway_port")
            url = f"http://127.0.0.1:{port}/v1"
            try:
                http_body(url, "/global/health", None, timeout=1)
                http_body(url, "/global/config", token, timeout=1)
            except HTTPError as error:
                if error.code in (401, 403):
                    raise Failure("gateway_auth_unverified") from None
                time.sleep(0.05)
                continue
            except URLError:
                time.sleep(0.05)
                continue
            try:
                http_body(url, "/global/config", None, timeout=1)
            except HTTPError as error:
                check(error.code in (401, 403), "gateway_auth_unverified")
                return url
            raise Failure("gateway_auth_unverified")
        time.sleep(0.05)
    raise Failure("gateway_startup_timeout")


def stream_events(stream):
    events = []
    for frame in re.split(r"\r?\n\r?\n", stream):
        data = "\n".join(line[5:].lstrip(" ") for line in frame.splitlines()
                         if line.startswith("data:"))
        if data and data != "[DONE]":
            event = json.loads(data)
            check(isinstance(event, dict), "invalid_sse_event")
            events.append(event)
    return events


def stream_counts(stream):
    events = stream_events(stream)
    types = [event.get("type") for event in events]
    check(types.count("chat.done") == 1 and "chat.error" not in types, "gateway_turn_failed")
    terminal = types.index("chat.done")
    check(any(isinstance(event.get("delta"), str) and event["delta"].strip()
              for event in events[:terminal] if event.get("type") == "chat.delta")
          and "chat.delta" not in types[terminal + 1:], "missing_model_answer")
    return {"done": 1, "errors": 0}


def safe_id(value):
    check(isinstance(value, str) and 0 < len(value) <= 512 and bool(value.strip()), "invalid_id")
    return value


class Turn:
    def __init__(self, context, phase):
        self.context = context
        self.phase = phase
        self.marker = secrets.token_hex(24)
        self.native_path = context.workspace / (phase + ".txt")
        self.native_path.write_text(self.marker, encoding="ascii")
        self.mcp_marker = secrets.token_hex(24)
        self.calls = {}
        self.results = {}
        self.requests = 0
        self.session = None
        self.source = None
        self.stream = None
        self.decisions = []
        self.failure = None
        self.active = True
        self.chat_active = False
        self.lock = threading.Lock()

    def fail(self, category):
        self.failure = self.failure or category
        raise Failure(self.failure)

    def model_request(self, endpoint, *, results=(), calls=None):
        """Called by the protocol probe when observing one real model request."""
        with self.lock:
            try:
                check(self.active and self.chat_active, "model_request_outside_chat")
                target = urlsplit(endpoint)
                try:
                    loopback = ipaddress.ip_address(target.hostname).is_loopback
                except ValueError:
                    loopback = target.hostname == "localhost"
                if self.context.model == "loopback":
                    check(target.scheme in ("http", "https") and loopback,
                          "model_boundary_mismatch")
                else:
                    check(target.scheme == "https" and target.hostname and not loopback,
                          "model_boundary_mismatch")
                self.requests += 1
                for role, (call_id, issued_at) in self.calls.items():
                    if any(item.get("tool_use_id") == call_id for item in results):
                        rejected = role == "mcp" and self.phase == "rejected"
                        expected = {"native_read": self.marker, "mcp": self.mcp_marker}.get(role)
                        correlated_result(results, call_id, None if rejected else expected,
                                          rejected=rejected)
                        previous = self.results.get(role)
                        check(self.requests > issued_at, "missing_model_continuation")
                        if previous:
                            check(previous == call_id, "ambiguous_tool_result")
                        self.results[role] = call_id
                for role, call_id in (calls or {}).items():
                    safe_id(call_id)
                    check(role not in self.calls and call_id not in self.context.call_ids,
                          "reused_tool_call_id")
                    check(all(item.get("tool_use_id") != call_id for item in results),
                          "tool_result_precedes_call")
                    self.calls[role] = call_id, self.requests
                    self.context.call_ids.add(call_id)
            except Exception as error:
                self.fail(str(error) if isinstance(error, Failure) else "invalid_model_evidence")

    def chat(self, session, body, *, approves_mcp, approves_read):
        """Run the gateway stream and service approved fixture-only permissions."""
        from concurrent.futures import ThreadPoolExecutor

        try:
            check(self.active and self.stream is None and session in self.context.sessions,
                  "unowned_or_duplicate_chat")
            self.session = session
            self.source = body.get("acp_model_source")
            check(self.source in MODEL_SOURCES, "invalid_model_source")
            options = {**body.get("options", {}), "full_access": False,
                       "cwd": str(self.context.workspace)}
            payload = {**body, "options": options, "session_id": session}
            self.chat_active = True
            seen = set()
            with ThreadPoolExecutor(max_workers=1) as pool:
                request = pool.submit(self.context.request, "/chat/stream" + self.context.query,
                                      payload, sse=True)
                while not request.done():
                    pending = json.loads(self.context.request("/permission" + self.context.query))
                    for row in pending:
                        if row["session_id"] != session or row["id"] in seen:
                            continue
                        seen.add(row["id"])
                        meta = row["metadata"]
                        check(meta.get("requested_channel") == "desktop-acp", "foreign_approval_channel")
                        mcp = approves_mcp(meta)
                        if mcp:
                            decision = "reject" if self.phase != "mounted" else "once"
                        else:
                            decision = "once" if approves_read(meta) else "reject"
                        route = "/permission/" + quote(safe_id(row["id"]), safe="") + "/reply"
                        route += self.context.query
                        check(json.loads(self.context.request(route, {"reply": decision})) is True,
                              "permission_reply_failed")
                        if mcp:
                            self.decisions.append(decision)
                    time.sleep(0.05)
                self.stream = request.result()
            self.verify_readback(session)
            return self.stream
        except Exception as error:
            self.fail(str(error) if isinstance(error, Failure) else "gateway_chat_failed")
        finally:
            self.chat_active = False

    def verify_readback(self, session):
        route = "/session/" + quote(session, safe="")
        summary = json.loads(self.context.request(route + "/ui/summary" + self.context.query))
        options = json.loads(self.context.request(route + "/acp-options" + self.context.query))
        binding = summary.get("agent_binding") or {}
        check(binding.get("acp_agent") == self.context.agent, "backend_binding_mismatch")
        check(summary.get("full_access") is False, "unexpected_full_access")
        check(options.get("acp_model_source") == self.source, "model_source_mismatch")

    def evidence(self, audit, offset):
        if self.failure is not None:
            raise Failure(self.failure)
        check(self.stream is not None, "chat_not_observed")
        counts = stream_counts(self.stream)
        if audit.exists():
            with audit.open("rb") as stream:
                stream.seek(offset)
                routes = stream.read().decode("ascii").splitlines()
        else:
            routes = []
        check(routes == ([self.context.mcp_transport] if self.phase == "mounted" else []),
              "unexpected_mcp_audit")
        check(set(self.calls) == set(self.results), "missing_tool_result")
        try:
            verify_turn({**counts, "calls": self.results, "model_requests": self.requests,
                         "mcp_calls": len(routes), "mcp_decisions": self.decisions},
                        self.phase in ("mounted", "rejected"), self.phase == "rejected")
        except AssertionError as error:
            # verify_turn owns these fixed messages. Do not report model or tool data.
            raise Failure("invalid_coexistence_evidence") from error
        return {**counts, "model_source": self.source, "model_requests": self.requests,
                "mcp_calls": len(routes), "mcp_decisions": self.decisions,
                "session": self.context.redact_id(self.session),
                "calls": {role: self.context.redact_id(value) for role, value in self.results.items()}}


class Context:
    def __init__(self, *, agent, model, architecture, root, workspace, env, credential_ref, report):
        self.agent, self.model, self.architecture = agent, model, architecture
        self.root, self.workspace, self.env = root, workspace, env
        self.credential_ref = credential_ref
        self.query = "?" + urlencode({"directory": str(workspace)})
        self.url = self.job = None
        self.sessions = set()
        self.call_ids = set()
        self.token = secrets.token_hex(32)
        self._report = report
        self._phase = None
        self.mcp_transport = "sse"

    def redact_id(self, value):
        return hashlib.sha256((self.token + value).encode()).hexdigest()[:20]

    def request(self, route, body=None, method=None, *, sse=False):
        return http_body(self.url, route, self.token, body, method, sse=sse)

    def new_session(self):
        session = safe_id(json.loads(self.request("/session" + self.query, {"title": "ACP Windows fixture"}))["id"])
        check(session not in self.sessions, "duplicate_session")
        self.sessions.add(session)
        return session

    def adapter_identity(self, pid, version):
        """Observe a live adapter/engine process contained in the gateway's job."""
        import cargo_slot as win

        C, W = win.C, win.W
        check(type(pid) is int and 1 < pid <= 0xFFFFFFFF and isinstance(version, str)
              and re.fullmatch(VERSION, version), "invalid_adapter_identity")
        handle = win.require_win(win.open_process(win.PROCESS_QUERY_LIMITED_INFORMATION, False, pid))
        try:
            member = W.BOOL()
            is_in_job = win.win_api("IsProcessInJob", W.BOOL, W.HANDLE, W.HANDLE, C.POINTER(W.BOOL))
            win.require_win(is_in_job(handle, self.job, C.byref(member)))
            check(member.value and pid != self.gateway_pid, "unowned_adapter_process")
            architecture = native_architecture(handle)
            check(architecture == self.architecture, "adapter_architecture_mismatch")
            path = C.create_unicode_buffer(32768)
            length = W.DWORD(len(path))
            image = win.win_api("QueryFullProcessImageNameW", W.BOOL, W.HANDLE, W.DWORD,
                                W.LPWSTR, C.POINTER(W.DWORD))
            win.require_win(image(handle, 0, path, C.byref(length)))
            identity = {"version": version, "architecture": architecture,
                        "sha256": sha256(Path(path.value))}
            if identity not in self._report["adapters"]:
                self._report["adapters"].append(identity)
        finally:
            win._winapi.CloseHandle(handle)

    def employee_diagnostics_observed(self):
        check(self.agent == "employee-acp" and "employee" not in self._report,
              "unexpected_employee_evidence")
        self._report["employee"] = {"authenticated_host_diagnostics": True, "turns": {}}

    def employee_turn(self, phase, stream, *, gateway_session, acp_session):
        """Record a stream and its observed backend session from the authenticated host."""
        try:
            check(self.agent == "employee-acp" and "employee" in self._report,
                  "unexpected_employee_evidence")
            turns = self._report["employee"]["turns"]
            phases = ("authenticated", "reconnected", "stopped")
            check(len(turns) < len(phases) and phase == phases[len(turns)],
                  "unexpected_employee_turn_order")
            gateway_session = self.redact_id(safe_id(gateway_session))
            acp_session = self.redact_id(safe_id(acp_session))
            events = stream_events(stream)
            done = [event for event in events if event["type"] == "chat.done"]
            check(len(done) == 1 and
                  self.redact_id(safe_id(done[0].get("session_id"))) == gateway_session and
                  not any(event["type"] in ("chat.error", "chat.tool", "chat.tool_calls") for event in events),
                  "employee_invalid_stream")
            cancelled = done[0].get("finish_reason") == "cancelled"
            check(cancelled == (phase == "stopped"), "employee_invalid_stop")
            if not cancelled:
                stream_counts(stream)
            if turns:
                original = turns["authenticated"]
                check(original["session"] == gateway_session and original["acp_session"] == acp_session,
                      "employee_session_changed")
            turns[phase] = {"session": gateway_session, "acp_session": acp_session,
                            "cancelled": cancelled}
        except BaseException as error:
            record_failure(self._report, error)
            raise

    @contextmanager
    def coexistence(self, *, transport="sse"):
        """Keep a single read-only MCP server across mount and removal."""
        check(self.agent != "employee-acp" and self._phase is None, "duplicate_coexistence_fixture")
        check(transport in MCP_TRANSPORTS, "invalid_mcp_transport")
        self._phase = 0
        self.mcp_transport = transport
        self._report["mcp_transport"] = transport
        self._mcp_attachment = self.root / "attachment.txt"
        self._mcp_attachment.touch(exist_ok=False)
        self._mcp_audit = self.root / "mcp-audit.txt"
        with readonly_mcp(self._mcp_attachment, self._mcp_audit, transport) as config:
            yield config
        self._verify_audit()

    def _verify_audit(self):
        for audit in (self._mcp_audit, self._mcp_audit.with_suffix(".success.log")):
            observed = audit.read_text(encoding="ascii").splitlines() if audit.exists() else []
            check(observed == [self.mcp_transport], "unexpected_mcp_audit")

    @contextmanager
    def turn(self, phase):
        try:
            check(self._phase is not None and self._phase < len(PHASES)
                  and phase == PHASES[self._phase], "unexpected_turn_order")
            self._report["stage"] = phase
            turn = Turn(self, phase)
            self._mcp_attachment.write_text(turn.mcp_marker, encoding="ascii")
            before = self._mcp_audit.stat().st_size if self._mcp_audit.exists() else 0
            try:
                yield turn
                self._report["turns"][phase] = turn.evidence(self._mcp_audit, before)
            finally:
                turn.active = False
            self._phase += 1
        except BaseException as error:
            record_failure(self._report, error)
            raise

    def finish(self):
        check(self._report["first_failure"] is None, "probe_caught_failure")
        if self.agent == "employee-acp":
            employee = self._report.get("employee", {})
            check(employee.get("authenticated_host_diagnostics") is True, "employee_diagnostics_missing")
            check(tuple(employee["turns"]) == ("authenticated", "reconnected", "stopped"),
                  "employee_authenticated_turn_evidence_required")
            check(self._report["adapters"], "adapter_identity_missing")
            return
        check(tuple(self._report["turns"]) == PHASES, "incomplete_turns")
        check(self._report["adapters"], "adapter_identity_missing")
        self._verify_audit()


def record_failure(report, error):
    if report["first_failure"] is None:
        category = str(error) if isinstance(error, Failure) else {
            KeyboardInterrupt: "interrupted", HTTPError: "gateway_http_error",
        }.get(type(error), "operation_failed")
        report["first_failure"] = {"stage": report["stage"], "category": category}
        if isinstance(error, HTTPError):
            report["first_failure"]["http_status"] = error.code


def accept(args):
    report = {"schema": 1, "agent": args.agent, "model": args.model, "architecture": None,
              "stage": "host", "gateway": {}, "adapters": [], "turns": {},
              "first_failure": None, "exit_code": 1}
    root = None
    try:
        report["architecture"] = architecture = host_architecture()
        report["windows_build"] = sys.getwindowsversion().build
        report["stage"] = "gateway_artifact"
        path = Path(args.gateway)
        check(path.is_absolute() and path.suffix.lower() == ".exe" and path.is_file(), "invalid_gateway_exe")
        binary = path.resolve(strict=True)
        check(pe_architecture(binary) == architecture, "gateway_architecture_mismatch")
        report["gateway"]["sha256"] = sha256(binary)
        report["stage"] = "environment"
        root = create_private_root(Path(args.private_parent).absolute())
        if args.keep_private:
            # Paths are emitted locally on stderr, never included in the shareable receipt.
            print(f"Private evidence directory: {root}", file=sys.stderr)
        workspace = root / "workspace"
        workspace.mkdir()
        env = private_environment(root)
        credential_ref = os.environ.get(args.credential_env) if args.credential_env else None
        check(not args.credential_env or credential_ref, "credential_reference_missing")
        ctx = Context(agent=args.agent, model=args.model, architecture=architecture, root=root,
                      workspace=workspace, env=env, credential_ref=credential_ref, report=report)
        seed_gateway(Path(env["HOME"]), workspace, ctx.token)
        with open(os.devnull, "w", encoding="utf-8") as quiet, redirect_stdout(quiet), redirect_stderr(quiet):
            report["stage"] = "probe_load"
            probe, report["probe_sha256"] = load_probe(args.agent)
            report["stage"] = "gateway_version"
            version_log = root / "gateway-version.log"
            with native_process([str(binary), "--version"], workspace, env, version_log, {}) as (child, _):
                check(child.wait(timeout=10) == 0, "gateway_version_failed")
            version = re.search(rf"(?im)^shiju ({VERSION})\s*$",
                                version_log.read_text(encoding="utf-8", errors="replace"))
            check(version is not None, "gateway_version_unverified")
            report["gateway"]["version"] = version[1]
            report["stage"] = "gateway_start"
            gateway_log = root / "gateway.log"
            command = [str(binary), "gateway", "--host", "127.0.0.1", "--port", "0"]
            with native_process(command, workspace, env, gateway_log, report["gateway"]) as (child, job):
                try:
                    check(native_architecture(child.handle) == architecture, "gateway_architecture_mismatch")
                    ctx.gateway_pid, ctx.job = child.pid, job
                    ctx.url = wait_gateway(child, gateway_log, ctx.token)
                    report["stage"] = "probe"
                    check(probe(ctx) is None, "unexpected_probe_return")
                    ctx.finish()
                    report["stage"] = "gateway_exit"
                    check(child.poll() is None, "gateway_exited_before_cleanup")
                except BaseException as error:
                    record_failure(report, error)
                    raise
        check(report["gateway"].get("job_terminated") is True
              and report["gateway"].get("process_exit_code") == 1
              and report["gateway"].get("remaining_processes") == 0, "gateway_cleanup_unverified")
        ctx.finish()
        report["stage"] = "complete"
        report["exit_code"] = 0
    except (Exception, KeyboardInterrupt, SystemExit) as error:
        record_failure(report, error)
        if isinstance(error, KeyboardInterrupt):
            report["exit_code"] = 130
    finally:
        if root and not args.keep_private:
            try:
                shutil.rmtree(root)
            except OSError:
                report["private_cleanup_failed"] = True
                report["stage"] = "private_cleanup"
                record_failure(report, Failure("private_cleanup_failed"))
                if report["exit_code"] == 0:
                    report["exit_code"] = 1
    report["turn_count"] = len(report.get("employee", report)["turns"])
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list-agents", action="store_true")
    parser.add_argument("--agent", choices=canonical_keys())
    parser.add_argument("--gateway", default=os.environ.get("SHIJU_ACP_WINDOWS_GATEWAY"))
    parser.add_argument("--expect", choices=("deep",))
    parser.add_argument("--model", choices=("loopback", "real"), default="loopback")
    parser.add_argument("--credential-env", help="Read the credential reference from this environment variable")
    parser.add_argument("--private-parent", default=os.environ.get("TEMP"))
    parser.add_argument("--keep-private", action="store_true")
    args = parser.parse_args(argv)
    if args.list_agents:
        print("\n".join(canonical_keys()))
        return 0
    if not all((args.agent, args.gateway, args.expect, args.private_parent)):
        parser.error("--agent, --gateway, --expect deep and a private parent (or TEMP) are required")
    if args.credential_env and args.model != "real":
        parser.error("--credential-env requires --model real")
    if os.name == "nt":
        from cargo_slot import stop_on_signal

        with stop_on_signal(interrupt):
            report = accept(args)
    else:
        report = accept(args)
    print(json.dumps(report, ensure_ascii=True))
    return report["exit_code"]


def interrupt(_signum, _frame):
    raise KeyboardInterrupt


if __name__ == "__main__":
    sys.exit(main())
