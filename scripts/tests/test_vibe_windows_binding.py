"""Windows binding semantics and real private-file boundaries; run at regression."""
from contextlib import contextmanager
import importlib.util
import os
from pathlib import Path
import sys
import tempfile
from types import ModuleType, SimpleNamespace
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "patches/acp-model-source/vibe"


def load_binding(windows_io):
    package = ModuleType("vibe_windows_binding_fixture")
    package.__path__ = []
    package._shiju_windows_io = windows_io
    spec = importlib.util.spec_from_file_location(package.__name__ + ".binding", HERE / "windows_binding.py")
    module = importlib.util.module_from_spec(spec)
    with patch.dict(sys.modules, {package.__name__: package}):
        spec.loader.exec_module(module)
    return module


class VibeWindowsBindingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.closed = []

        @contextmanager
        def parents(path):
            try:
                yield
            finally:
                self.closed.append(path.parent)

        @contextmanager
        def private_file(path):
            with path.open("rb") as stream:
                yield stream

        self.io = SimpleNamespace(parents=Mock(side_effect=parents), private_file=Mock(side_effect=private_file))
        self.binding = load_binding(self.io)
        self.addCleanup(self.binding._pins.close)

    def test_credential_is_reloaded_without_global_configuration_fallback(self):
        path = self.root / "session-model.toml"
        path.write_text('active_model = "selected"\n')
        self.assertEqual(self.binding.read_model_binding(path, self.root)["active_model"], "selected")
        path.write_text('active_model = "new"\n')
        self.assertEqual(self.binding.read_model_binding(path, self.root)["active_model"], "new")
        self.io.private_file.assert_called_once_with(path)
        with self.assertRaises(ValueError):
            self.binding.read_model_binding(path, self.root / "other")
        path.write_bytes(b"x" * (1024 * 1024 + 1))
        with self.assertRaisesRegex(ValueError, "exceeds limit"):
            self.binding.read_model_binding(path, self.root)

    def test_history_reference_pins_all_private_levels_and_reuses_existing_history(self):
        reference = "vw-session-model:" + "a" * 64
        history = self.root / "acp-vibe-state" / ("a" * 64) / "sessions"
        with patch.dict(os.environ, {"SHIJU_VIBE_HISTORY": str(history)}):
            self.assertEqual(self.binding.history_directory(reference), history)
            self.assertEqual(self.binding.history_directory(reference), history)
        self.assertEqual(self.io.parents.call_count, 3)
        self.assertEqual(self.closed, [])
        self.binding._pins.close()
        self.assertEqual(self.closed, [history, history.parent, history.parent.parent])

    def test_history_rejects_mismatched_session_and_missing_host_path_before_io(self):
        reference = "vw-session-model:" + "a" * 64
        for path in (None, self.root / "acp-vibe-state" / ("b" * 64) / "sessions",
                     self.root / "other" / ("a" * 64) / "sessions"):
            with patch.dict(os.environ, {}, clear=True):
                if path is not None:
                    os.environ["SHIJU_VIBE_HISTORY"] = str(path)
                with self.assertRaises(ValueError):
                    self.binding.history_directory(reference)
        self.io.parents.assert_not_called()

    def test_failed_dacl_check_closes_earlier_pins_and_never_caches_history(self):
        history = self.root / "acp-vibe-state" / ("a" * 64) / "sessions"
        valid = self.io.parents.side_effect
        self.io.parents.side_effect = [valid(history.parent.parent / ".pin"), OSError("DACL")]
        with patch.dict(os.environ, {"SHIJU_VIBE_HISTORY": str(history)}):
            with self.assertRaisesRegex(OSError, "DACL"):
                self.binding.history_directory("vw-session-model:" + "a" * 64)
        self.assertEqual(self.closed, [history.parent.parent])
        self.assertEqual(self.binding._histories, {})


@unittest.skipUnless(sys.platform == "win32", "native Windows DACLs required")
class VibeNativeWindowsBindingTests(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location("vibe_test_windows_io", HERE.parent / "grok/windows_io.py")
        self.win = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.win)
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "私有 Vibe"
        self.win.mkdir(self.root)
        self.binding = load_binding(self.win)
        self.addCleanup(self.binding._pins.close)

    def test_native_binding_reads_private_file_and_rejects_hardlink(self):
        path = self.root / "session-model.toml"
        path.write_text('active_model = "private"\n')
        os.link(path, self.root / "alias")
        with self.assertRaises(OSError):
            self.binding.read_model_binding(path, self.root)
        (self.root / "alias").unlink()
        self.assertEqual(self.binding.read_model_binding(path, self.root)["active_model"], "private")

    def test_native_history_requires_protected_dacl_at_each_level(self):
        namespace = self.root / "acp-vibe-state"
        self.win.mkdir(namespace)
        scope = namespace / ("a" * 64)
        self.win.mkdir(scope)
        history = scope / "sessions"
        history.mkdir()  # Inherited, unprotected; must not be silently repaired.
        with patch.dict(os.environ, {"SHIJU_VIBE_HISTORY": str(history)}):
            with self.assertRaises(OSError):
                self.binding.history_directory("vw-session-model:" + "a" * 64)
