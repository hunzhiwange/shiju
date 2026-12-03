"""Exact Windows overlay application, without a supplier process or package install."""
import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "patches/acp-model-source/vibe"
spec = importlib.util.spec_from_file_location("vibe_windows_overlay", HERE / "prepare_windows_overlay.py")
overlay = importlib.util.module_from_spec(spec)
spec.loader.exec_module(overlay)


class VibeWindowsOverlayTests(unittest.TestCase):
    def test_windows_overlay_removes_unix_only_binding_and_retains_policy_checks(self):
        patch = (ROOT / "docs/shiju/acp-model-source/evidence/vibe/mistral-vibe-3.0.4-session-binding.patch").read_text()
        # The new-file section is the exact supplier binding before host approval.
        lines = patch.split("--- a/vibe/core/config/builder.py")[0].splitlines(keepends=True)[3:]
        source = "".join(line[1:] for line in lines).encode()
        name = "vibe/core/config/session_model_binding.py"
        metadata = json.loads((HERE / "windows-overlay.json").read_text())
        # Reconstruct the small approval addition without applying its other files.
        approval = (HERE / "linux-host-approval.patch").read_bytes().split(b"--- a/vibe/app_server/_runtime.py")[0]
        files = overlay.apply_patch({name: source}, approval)
        self.assertEqual(overlay.digest(files[name]), metadata["binding_before"])
        result = overlay.apply_patch(files, (HERE / "windows-session-binding.patch").read_bytes())[name]
        self.assertEqual(overlay.digest(result), metadata["binding_after"])
        self.assertNotIn(b"os.getuid", result)
        self.assertNotIn(b"os.O_NOFOLLOW", result)
        self.assertIn(b'origins.get(key) == "admin"', result)
        self.assertIn(b"history_directory(reference)", result)
        self.assertIn(b"missing managed Windows Vibe session reference", result)
        self.assertIn(b'sys.platform == "win32" and ENV in os.environ', result)

    def test_exact_patch_refuses_changed_input_and_unlisted_paths(self):
        patch = b"--- a/file.py\n+++ b/file.py\n@@ -1 +1 @@\n-old\n+new\n"
        self.assertEqual(overlay.apply_patch({"file.py": b"old\n"}, patch)["file.py"], b"new\n")
        with self.assertRaisesRegex(ValueError, "source differs"):
            overlay.apply_patch({"file.py": b"changed\n"}, patch)
        with self.assertRaisesRegex(ValueError, "unexpected.*path"):
            overlay.apply_patch({"other.py": b"old\n"}, patch)
