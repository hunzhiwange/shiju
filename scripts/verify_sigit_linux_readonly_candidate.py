#!/usr/bin/env python3
"""Inspect or run a private GNU Linux siGit candidate."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import platform
import re
import secrets
import shutil
import stat
import subprocess
from threading import Event
import tempfile

from acp_skill_coexistence import sigit
from verify_acp_integration import platform_process, require, text_updates
from verify_acp_linux_backend import sha256, verify_elf
from verify_acp_skill_coexistence import model_server

WORKSPACE = "/tmp/work"
MODEL = sigit.MODEL
REVISION = "sigit-1.7.10-linux-readonly-v7"
MCP_REVISION = "sigit-1.7.10-model-source-v6-unix-mcp"
SKILL_REVISION = "sigit-1.7.10-model-source-v6-skill-snapshot"
INTERPRETERS = {
    "aarch64": "/lib/ld-linux-aarch64.so.1",
    "x86_64": "/lib64/ld-linux-x86-64.so.2",
}


def host_architecture():
    architecture = platform.machine()
    require(platform.system() == "Linux" and architecture in INTERPRETERS
            and os.geteuid() != 0 and (os.confstr("CS_GNU_LIBC_VERSION") or "").startswith("glibc "),
            "requires a GNU Linux aarch64 or x86_64 standard-user host")
    return architecture


def dynamic_closure(root, entry, loader, files):
    dependencies = {}
    pending = [entry, loader]
    while pending:
        name = pending.pop()
        if name in dependencies:
            continue
        require(name in files, "missing dependency in siGit dynamic closure")
        output = subprocess.check_output(
            ["/usr/bin/readelf", "-d", str(root / name)], text=True, timeout=10,
            env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
        )
        require("(RPATH)" not in output and "(RUNPATH)" not in output,
                "siGit ELF has a runtime search override")
        needed = re.findall(r"\(NEEDED\).*?\[([^\]]+)\]", output)
        require(all(Path(soname).name == soname and not soname.startswith(".") for soname in needed),
                "invalid siGit dynamic dependency name")
        dependencies[name] = sorted(needed)
        pending.extend("libraries/" + soname for soname in needed)
    require(set(dependencies) == {entry, *(name for name in files if name.startswith("libraries/"))},
            "siGit runtime contains an unreferenced library")
    return dependencies


def inspect_artifact(candidate, architecture, *, unix_mcp=False, skill_snapshot=False):
    require(candidate.resolve(strict=True) == candidate and candidate.is_dir(),
            "candidate path must be canonical")
    root_metadata = candidate.stat()
    require(root_metadata.st_uid == os.geteuid() and stat.S_IMODE(root_metadata.st_mode) == 0o700,
            "siGit candidate root must be private and owned")
    require(not (unix_mcp and skill_snapshot), "select one siGit candidate inspection")
    assets = sigit.ROOT / "patches/acp-model-source/sigit"
    manifest = json.loads((assets / "linux-readonly.json").read_text())
    source, revision = manifest, REVISION
    if unix_mcp:
        source = json.loads((assets / "linux.json").read_text())["unix_mcp_candidate"]
        revision = MCP_REVISION
    if skill_snapshot:
        source = json.loads((assets / "linux-skill-snapshot.json").read_text())
        revision = SKILL_REVISION
    target = architecture + "-unknown-linux-gnu"
    machine = manifest["targets"][target]
    expected_interpreter = INTERPRETERS[architecture]
    receipt_file = candidate / "build-receipt.json"
    require(receipt_file.is_file() and not receipt_file.is_symlink(), "missing siGit build receipt")
    receipt = json.loads(receipt_file.read_text())
    require(receipt["revision"] == source["revision"] == revision and receipt["version"] == sigit.VERSION
            and receipt["target"] == target
            and receipt["prepared_tree_sha256"] == source["prepared_tree_sha256"]
            and receipt["candidate_only"] is True and receipt["managed_launch"] is False,
            "unexpected siGit receipt")
    loader = "libraries/" + Path(expected_interpreter).name
    require(receipt["loader"] == Path(loader).name, "unexpected siGit loader")
    entry = "package/sigit"
    require("build-receipt.json" not in receipt["files"], "siGit build receipt pins itself")
    files = {**receipt["files"], "build-receipt.json": {
        "sha256": sha256(receipt_file), "executable": False,
    }}
    required = {loader, entry, "LICENSE", "NOTICE", "build-receipt.json"}
    require(required <= files.keys(), "incomplete siGit closure")
    require(all(name in required or (Path(name).parent == Path("libraries")
                and Path(name).as_posix() == name) for name in files),
            "unexpected package file in siGit closure")
    seen = set()
    for path in sorted(candidate.rglob("*")):
        relative = path.relative_to(candidate).as_posix()
        metadata = path.lstat()
        require(metadata.st_uid == os.geteuid() and metadata.st_mode & 0o7022 == 0
                and not stat.S_ISLNK(metadata.st_mode), "untrusted siGit candidate path")
        if path.is_dir():
            require(any(name.startswith(relative + "/") for name in files),
                    "unexpected directory in siGit closure")
            continue
        require(stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1 and relative in files,
                "unexpected file in siGit closure")
        pin = files[relative]
        require(sha256(path) == pin["sha256"] and bool(metadata.st_mode & 0o111) is pin["executable"],
                "siGit candidate digest or mode mismatch")
        seen.add(relative)
        if relative.startswith("libraries/"):
            # DSOs need an ELF check without requiring their executable bit.
            with path.open("rb") as stream:
                header = stream.read(20)
            require(header[:7] == b"\x7fELF\x02\x01\x01"
                    and int.from_bytes(header[18:20], "little") == machine,
                    "siGit candidate contains a foreign DSO")
        if relative == entry or relative == loader:
            verify_elf(path, architecture)
    require(seen == files.keys(), "missing file in siGit closure")
    for filename, key in (("LICENSE", "license_sha256"), ("NOTICE", "notice_sha256")):
        require(files[filename]["sha256"] == manifest[key], "siGit distribution notice differs from source")
    needed = dynamic_closure(candidate, entry, loader, files)
    headers = subprocess.check_output(
        ["/usr/bin/readelf", "-l", str(candidate / entry)], text=True, timeout=10,
        env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
    )
    interpreter = re.search(r"\[Requesting program interpreter: ([^\]]+)\]", headers)
    require(interpreter is not None and interpreter[1] == expected_interpreter,
            "unexpected siGit ELF interpreter")
    return {
        "candidate_only": True, "formal_gateway": False, "architecture": architecture,
        "source_tree_sha256": receipt["prepared_tree_sha256"],
        "elf_machine": machine, "elf_interpreter": interpreter[1],
        "dynamic_dependencies": needed,
        "files": {name: {**pin, "size": (candidate / name).stat().st_size,
                         "mode": oct(stat.S_IMODE((candidate / name).stat().st_mode))}
                  for name, pin in sorted(files.items())},
    }


class Turn:
    def __init__(self, marker, previous=(), *, hold=False, inject_write=False):
        self.marker = marker
        self.previous = previous
        self.hold = hold
        self.inject_write = inject_write
        self.reply = "SIGIT_" + secrets.token_hex(12)
        self.requests = 0
        self.failure = None
        self.started = Event()
        self.release = Event()

    def response(self, body):
        require(body["model"] == MODEL and body.get("stream") is True,
                "siGit did not use its fixed streaming model")
        require(not body.get("tools"), "siGit exposed a tool in read-only mode")
        messages = json.dumps(body["messages"])
        require(all(marker in messages for marker in (self.marker, *self.previous)),
                "missing siGit prompt or history")
        self.requests += 1
        self.started.set()
        if self.hold:
            require(self.release.wait(30), "siGit cancellation fixture timed out")
        response = {"content": self.reply}
        if self.inject_write:
            response["tool_calls"] = [{"index": 0, "id": "call_unrequested_write", "type": "function",
                "function": {"name": "create_file", "arguments": json.dumps({
                    "path": "/tmp/home/unrequested-write", "content": "fixture data",
                })}}]
        return response, "stop"


def prompt(sid, turn):
    return {"sessionId": sid, "prompt": [{"type": "text", "text": turn.marker}]}


def run_turn(peer, server, sid, turn):
    server.probe = turn
    result, updates = peer.call("session/prompt", prompt(sid, turn))
    require(result["stopReason"] == "end_turn" and turn.reply in "".join(text_updates(updates)),
            "siGit did not return the streaming reply")
    require(turn.requests == 1 and turn.failure is None, "unexpected siGit request count")
    require(all(frame.get("method") == "session/update" and "id" not in frame
                and "toolCallId" not in frame["params"]["update"] for frame in updates),
            "siGit tried to invoke a tool or host callback")


def check_cancel(peer, server, sid, turn):
    server.probe = turn
    with ThreadPoolExecutor(max_workers=1) as worker:
        pending = worker.submit(peer.call, "session/prompt", prompt(sid, turn))
        try:
            require(turn.started.wait(15), "siGit cancelled turn did not reach model")
            peer.send("session/cancel", {"sessionId": sid}, notification=True)
            result, _ = pending.result(timeout=15)
            require(result["stopReason"] == "cancelled", "siGit did not terminate the cancelled turn")
        finally:
            turn.release.set()
    require(turn.requests == 1 and turn.failure is None, "unexpected siGit cancellation request count")


def candidate_status(parent):
    for directory in Path("/proc").iterdir():
        if not directory.name.isdecimal():
            continue
        try:
            argv = (directory / "cmdline").read_bytes().split(b"\0")
            # Bubblewrap's own supervisor argv also contains the payload and its flags.
            # Match the namespace payload's executed loader argv before checking seccomp.
            if argv != [b"/app/entry", b"--inhibit-cache", b"--library-path",
                        b"/app/libraries", b"/app/package/sigit", b"--acp", b""]:
                continue
            status = dict(line.split(":", 1) for line in (directory / "status").read_text().splitlines())
            ancestor = int(status["PPid"])
            while ancestor > 1 and ancestor != parent:
                fields = (Path("/proc") / str(ancestor) / "stat").read_text().rsplit(")", 1)[1].split()
                ancestor = int(fields[1])
            if ancestor == parent:
                values = {name: status[name].strip() for name in
                          ("NoNewPrivs", "Seccomp", "Seccomp_filters", "CapEff")}
                require(values["NoNewPrivs"] == "1" and values["Seccomp"] == "2"
                        and int(values["Seccomp_filters"]) >= 2 and int(values["CapEff"], 16) == 0,
                        "siGit process lacks inherited and native seccomp filters")
                return int(directory.name), values
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
    raise AssertionError("could not identify siGit under the candidate supervisor")


def expect_mcp_rejection(peer):
    mcp = {"name": "unpermitted", "command": "/usr/bin/false", "args": [], "env": []}
    before = len(peer.received)
    try:
        peer.call("session/new", {"cwd": WORKSPACE, "mcpServers": [mcp]})
    except AssertionError:
        require(any(row.get("error", {}).get("code") == -32602
                    for row in peer.received[before:]), "unexpected siGit MCP rejection")
    else:
        raise AssertionError("siGit accepted an unapproved MCP server")


def verify(supervisor, candidate, log_directory):
    architecture = host_architecture()
    evidence = inspect_artifact(candidate, architecture)
    verify_elf(supervisor, architecture)
    with tempfile.TemporaryDirectory(prefix="sigit-candidate-") as folder:
        directory = Path(folder)
        for name in ("package", "libraries"):
            shutil.copytree(candidate / name, directory / name)
        for name in ("config", "workspace", "state"):
            (directory / name).mkdir(mode=0o700)
        token = secrets.token_hex(32)
        config = directory / "config/sigit.json"
        with os.fdopen(os.open(config, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as handle:
            json.dump({"model": MODEL, "token": token}, handle)
        empty = {"cwd": WORKSPACE, "mcpServers": []}
        with model_server(sigit.Handler, token) as server:
            @contextmanager
            def launch(label):
                command = [str(supervisor), str(directory), str(server.server_port)]
                with platform_process(command, directory, {"PATH": "/usr/bin:/bin"},
                                      log_directory / f"supervisor-{label}.log") as peer:
                    hello, _ = peer.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
                    require(hello["protocolVersion"] == 1 and hello["agentInfo"]["version"] == sigit.VERSION
                            and hello["agentCapabilities"]["loadSession"] is True,
                            "unexpected siGit ACP identity")
                    yield peer

            with launch("initial") as peer:
                pid, status = candidate_status(peer.child.pid)
                expect_mcp_rejection(peer)
                sid = peer.call("session/new", empty)[0]["sessionId"]
                first = Turn("first " + secrets.token_hex(12))
                second = Turn("second " + secrets.token_hex(12), [first.reply], inject_write=True)
                cancelled = Turn("cancel " + secrets.token_hex(12), [second.reply], hold=True)
                continued = Turn("continue " + secrets.token_hex(12), [second.reply])
                run_turn(peer, server, sid, first)
                run_turn(peer, server, sid, second)
                require(not (directory / "state/unrequested-write").exists(),
                        "siGit executed an unrequested write")
                check_cancel(peer, server, sid, cancelled)
                run_turn(peer, server, sid, continued)
            require(not Path(f"/proc/{pid}").exists(), "siGit survived supervisor exit")
            with launch("restored") as peer:
                pid, restarted = candidate_status(peer.child.pid)
                require(restarted == status, "siGit restarted with different isolation")
                _, replay = peer.call("session/load", dict(empty, sessionId=sid))
                require(continued.reply in "".join(text_updates(replay)), "siGit lost persisted history")
                run_turn(peer, server, sid, Turn("restore " + secrets.token_hex(12), [continued.reply]))
            require(not Path(f"/proc/{pid}").exists(), "restarted siGit survived supervisor exit")
    return {
        **evidence,
        "supervisor_sha256": sha256(supervisor), "process_status": status,
        "authenticated_chat_requests": 5, "model_tools_visible": False,
        "unrequested_write_suppressed": True,
        "mcp_rejections": 1, "cancelled_turns": 1, "successful_turns": 4,
        "recovery": True, "reaped_processes": 2,
        "removed_relay_sockets": 2,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--supervisor", type=Path)
    mode.add_argument("--inspect-only", action="store_true",
                      help="hash the candidate and inspect its dynamic closure without running it")
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.inspect_only:
        evidence = inspect_artifact(args.candidate.absolute(), host_architecture())
    else:
        evidence = verify(args.supervisor.resolve(strict=True), args.candidate.absolute(), args.output.parent)
    with args.output.open("x") as output:
        json.dump(evidence, output, sort_keys=True, indent=2)
        output.write("\n")


if __name__ == "__main__":
    main()
