import importlib.util
from pathlib import Path
from queue import Queue
import sys
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from acp_skill_coexistence.gemini_linux_acceptance import restore

INSTALL = (SCRIPTS.parent / "patches/acp-model-source/gemini/install_linux.py")
spec = importlib.util.spec_from_file_location("gemini_install_linux", INSTALL)
installer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)


class Peer:
    def __init__(self, **response):
        self.frames = Queue()
        self.frames.put({"id": 1, **response})
        self.calls = []

    def send(self, method, params):
        self.calls.append((method, params))
        return 1

    def call(self, method, params):
        self.calls.append((method, params))
        return {}, []


class GeminiLinuxAcceptanceTests(unittest.TestCase):
    def test_npm_target_requires_supported_linux_glibc(self):
        self.assertEqual(installer.npm_arch("Linux", "x86_64", "glibc"), "x64")
        self.assertEqual(installer.npm_arch("Linux", "aarch64", "glibc"), "arm64")
        for target in (
            ("Linux", "x86_64", "musl"),
            ("Linux", "armv7l", "glibc"),
            ("Darwin", "aarch64", ""),
        ):
            with self.subTest(target=target), self.assertRaises(RuntimeError):
                installer.npm_arch(*target)

    def test_resume_success_does_not_load(self):
        params = {"sessionId": "original", "cwd": "/workspace", "mcpServers": []}
        peer = Peer(result={})
        self.assertEqual(restore(peer, params), "session/resume")
        self.assertEqual(peer.calls, [("session/resume", params)])

    def test_only_method_not_found_loads_the_same_session(self):
        params = {"sessionId": "original", "cwd": "/workspace", "mcpServers": []}
        peer = Peer(error={"code": -32601})
        self.assertEqual(restore(peer, params), "session/load")
        self.assertEqual(peer.calls, [("session/resume", params), ("session/load", params)])
        peer = Peer(error={"code": -32603})
        with self.assertRaisesRegex(AssertionError, "resume failed"):
            restore(peer, params)
        self.assertEqual(peer.calls, [("session/resume", params)])
