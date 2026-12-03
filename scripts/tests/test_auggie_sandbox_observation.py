"""Synthetic proc fixtures for the strict observer; no real process is spawned."""
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_acp_linux_backend as backend


def digest(data):
    return hashlib.sha256(data).hexdigest()


class ProcFixture:
    def __init__(self, root):
        self.root = root
        self.owner = self.process(100, 1, 1000)
        self.process(110, 100, 1100)
        self.loader, self.node, self.guard = b"pinned loader", b"pinned node", b"pinned guard"
        self.worker(120, 1200)

    def process(self, pid, ppid, start):
        directory = self.root / str(pid)
        directory.mkdir(parents=True, exist_ok=True)
        fields = ["S", str(ppid), str(pid), str(pid)] + ["0"] * 15 + [str(start)]
        (directory / "stat").write_text(f"{pid} (name with ) delimiter) " + " ".join(fields))
        return {"pid": pid, "ppid": ppid, "start": start}

    def worker(self, pid, start, *, filters=2):
        self.process(pid, 110, start)
        directory = self.root / str(pid)
        (directory / "status").write_text(f"Uid:\t{os.getuid()}\t{os.getuid()}\t{os.getuid()}\t{os.getuid()}\n"
            f"NoNewPrivs:\t1\nSeccomp:\t2\nSeccomp_filters:\t{filters}\n")
        for current in (pid, self.owner["pid"]):
            namespaces = self.root / str(current) / "ns"
            namespaces.mkdir(exist_ok=True)
            for name in ("user", "net", "pid"):
                link = namespaces / name
                if not link.is_symlink():
                    link.symlink_to(f"{name}:[{current}]")
        (directory / "exe").write_bytes(self.loader)
        package = directory / "root/app/package"
        (package / "native").mkdir(parents=True)
        (package / "node").write_bytes(self.node)
        (package / "native/exec-lock.node").write_bytes(self.guard)
        rows = []
        for index, path in enumerate((package / "node", package / "native/exec-lock.node")):
            info = path.stat()
            rows.append(f"{index + 1:x}000-{index + 2:x}000 r-xp 00000000 "
                        f"{os.major(info.st_dev):02x}:{os.minor(info.st_dev):02x} {info.st_ino} /memfd:sealed (deleted)")
        (directory / "maps").write_text("\n".join(rows))

    def proof(self):
        return backend.sandboxed_candidate_proof(self.root, 120, self.owner, os.getuid(),
            digest(self.loader), digest(self.node), digest(self.guard), "app/package/native/exec-lock.node")


class NamespaceObservationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.proc = ProcFixture(Path(temporary.name))

    def test_new_sid_and_memfd_paths_are_accepted_only_with_the_full_boundary(self):
        proof = self.proc.proof()
        self.assertEqual(proof["seccomp_filters_minimum"], 2)
        self.assertEqual(proof["node_sha256"], digest(self.proc.node))

    def test_a_same_hash_process_outside_the_gateway_tree_is_not_owned(self):
        self.proc.process(120, 1, 1200)
        with self.assertRaisesRegex(ValueError, "ancestry"):
            self.proc.proof()

    def test_pid_reuse_or_shared_namespaces_are_rejected(self):
        self.proc.process(100, 1, 2000)
        with self.assertRaisesRegex(ValueError, "identity"):
            self.proc.proof()
        self.proc.process(100, 1, 1000)
        link = self.proc.root / "120/ns/net"
        link.unlink()
        link.symlink_to("net:[100]")
        with self.assertRaisesRegex(ValueError, "namespace"):
            self.proc.proof()

    def test_missing_guard_filter_or_actual_executable_mapping_is_rejected(self):
        status = self.proc.root / "120/status"
        original = status.read_text()
        status.write_text(original.replace("Seccomp_filters:\t2", "Seccomp_filters:\t1"))
        with self.assertRaisesRegex(ValueError, "seccomp"):
            self.proc.proof()
        status.write_text(original)
        maps = self.proc.root / "120/maps"
        maps.write_text(maps.read_text().splitlines()[0])
        with self.assertRaisesRegex(ValueError, "not mapped"):
            self.proc.proof()

    def test_loader_and_guard_bytes_are_checked_independently_of_names(self):
        (self.proc.root / "120/exe").write_bytes(b"other loader")
        with self.assertRaisesRegex(ValueError, "pinned loader"):
            self.proc.proof()
        (self.proc.root / "120/exe").write_bytes(self.proc.loader)
        (self.proc.root / "120/root/app/package/native/exec-lock.node").write_bytes(b"other guard")
        with self.assertRaisesRegex(ValueError, "differs from pin"):
            self.proc.proof()


class CounterObservationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.proc = ProcFixture(self.root / "proc")
        phases = {phase: {"assertions": 0, "effects": 0, "rejections": 0, "gateway_requests": 1}
                  for phase in backend.PHASES}
        self.context = backend.Context("auggie", "x86_64", self.root, self.root,
            {"HOME": str(self.root)}, {"gateway": Path("unused"), "acp": Path("unused"), "aionrs": Path("unused")}, phases)
        self.context._gateway_sid = self.context._observed_gateway_sid = self.context._sandbox_observed_sid = 100
        self.context._gateway_identity = self.proc.owner
        self.service = backend.CounterMcpService.__new__(backend.CounterMcpService)
        self.service.context = self.context
        self.service.marker, self.service.read_nonce, self.service.counter_nonce = "unique-counter", "read-secret", "counter-secret"
        self.service.script = "fixed reviewed counter script"
        self.service.executable_digest = digest(b"dash image")
        self.service.http_requests = []
        self.context._counter_services.append(self.service)
        self.original_path = Path

    def peer(self, pid, value):
        if pid != 120:
            self.proc.worker(pid, pid * 10, filters=1)
        directory = self.proc.root / str(pid)
        (directory / "exe").write_bytes(b"dash image")
        (directory / "cmdline").write_bytes(b"/app/entry\x00-c\x00" + self.service.script.encode() + b"\x00")
        counter = directory / "root/tmp" / self.service.marker
        counter.parent.mkdir(parents=True, exist_ok=True)
        counter.write_text(str(value) + "\n")
        counter.chmod(0o600)

    def http_result(self, approved, read_id, counter_id):
        self.service.http_requests = [{"model": "fixture", "messages": [
            {"role": "assistant", "tool_calls": [
                {"id": read_id, "function": {"name": "read_probe_coexistence"}},
                {"id": counter_id, "function": {"name": "execution_count_coexistence"}}]},
            {"role": "tool", "tool_call_id": read_id, "content": "read-secret:1" if approved else "permission denied"},
            {"role": "tool", "tool_call_id": counter_id, "content": "counter-secret:" + ("1" if approved else "0")},
        ]}]

    def observe(self, approved, read_id, counter_id):
        def path(value):
            return self.proc.root if str(value) == "/proc" else self.original_path(value)
        with patch.object(backend, "Path", side_effect=path):
            self.context.observe_counter_mcp(self.service, approved=approved,
                read_call_id=read_id, counter_call_id=counter_id, model="fixture")

    def test_provider_echo_without_an_owned_counter_file_cannot_create_a_receipt(self):
        self.http_result(True, "read-1", "count-1")
        with self.assertRaises(backend.AcceptanceError):
            self.observe(True, "read-1", "count-1")
        self.assertNotIn("loopback_mcp", self.context._candidate)

    def test_two_owned_peers_and_exact_result_ids_prove_one_and_zero_executions(self):
        self.peer(120, 1)
        self.http_result(True, "read-1", "count-1")
        self.observe(True, "read-1", "count-1")
        self.assertNotIn("loopback_mcp", self.context._candidate)
        self.peer(121, 0)
        self.http_result(False, "read-2", "count-2")
        self.observe(False, "read-2", "count-2")
        receipt = self.context._candidate["loopback_mcp"]
        self.assertEqual((receipt["approved"], receipt["rejected"]), (1, 0))
        self.assertEqual(receipt["source"], "reviewed_counter_service")

    def test_a_counter_result_under_a_different_call_id_is_rejected(self):
        self.peer(120, 1)
        self.http_result(True, "other-read", "other-count")
        with self.assertRaises(backend.AcceptanceError):
            self.observe(True, "read-1", "count-1")

    def test_the_http_recorder_rejects_unauthenticated_or_non_model_requests(self):
        class Base:
            def do_POST(self):
                self.seen = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            def send_error(self, status):
                self.error = status
        Handler = self.service.handler(Base)
        handler = Handler()
        raw = json.dumps({"model": "fixture", "messages": []}).encode()
        handler.rfile = BytesIO(raw)
        handler.server = SimpleNamespace(key="key")
        handler.client_address, handler.path = ("127.0.0.1", 1), "/v1/chat/completions"
        handler.headers = {"Content-Length": str(len(raw)), "Authorization": "Bearer wrong"}
        handler.do_POST()
        self.assertEqual(handler.error, 403)
        self.assertEqual(self.service.http_requests, [])
        handler.headers["Authorization"] = "Bearer key"
        handler.do_POST()
        self.assertEqual(self.service.http_requests, [{"model": "fixture", "messages": []}])


class ArtifactReceiptTests(unittest.TestCase):
    def context(self, root):
        phases = {phase: {"assertions": 0, "effects": 0} for phase in backend.PHASES}
        return backend.Context("auggie", "x86_64", root, root, {"HOME": str(root)},
            {"gateway": root / "unused", "acp": root / "unused", "aionrs": root / "unused"}, phases)

    def test_the_report_receipt_requires_exact_bytes_modes_and_members(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            node = root / "node"
            node.write_bytes(b"reviewed node")
            node.chmod(0o700)
            expected = {"node": {"sha256": digest(b"reviewed node"), "executable": True}}
            context = self.context(root)
            context.record_artifact_files(root, expected)
            self.assertEqual(context._candidate["runtime_files"], {"node": expected["node"]["sha256"]})
            extra = root / "extra"
            extra.mkdir()
            with self.assertRaises(backend.AcceptanceError):
                context.record_artifact_files(root, expected)
            extra.rmdir()
            node.write_bytes(b"changed node")
            with self.assertRaises(backend.AcceptanceError):
                context.record_artifact_files(root, expected)

    def test_redirected_payload_is_rejected_before_recording_it(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            outside = root / "outside"
            outside.write_bytes(b"reviewed node")
            (root / "node").symlink_to(outside)
            context = self.context(root)
            with self.assertRaises(backend.AcceptanceError):
                context.record_artifact_files(root, {
                    "node": {"sha256": digest(b"reviewed node"), "executable": False},
                    "outside": {"sha256": digest(b"reviewed node"), "executable": False}})
            self.assertNotIn("runtime_files", context._candidate)
