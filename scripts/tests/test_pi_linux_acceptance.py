import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import pi


class PiLinuxEntriesTests(unittest.TestCase):
    def test_pins_both_package_entries_and_rejects_wrong_target_or_engine(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            lock = json.loads(pi.LINUX_MANIFEST.read_text())
            entries = []
            for role, checksum in (("adapter", "upstream_entry_sha256"), ("engine", "entry_sha256")):
                pin = lock[role]
                package = root / pin["package"]
                entry = package / pin["entry"]
                entry.parent.mkdir(parents=True)
                (package / "package.json").write_text(json.dumps({
                    "name": pin["package"], "version": pin["version"],
                }))
                entry.write_bytes(role.encode())
                entry.chmod(0o700)
                pin[checksum] = hashlib.sha256(role.encode()).hexdigest()
                entries.append(entry)
            manifest = root / "manifest.json"
            manifest.write_text(json.dumps(lock))
            adapter, engine = entries
            with patch.object(pi, "LINUX_MANIFEST", manifest):
                for target in ("x86_64", "aarch64"):
                    self.assertEqual(pi.linux_native_entries(root, target), (adapter, engine))
                with self.assertRaisesRegex(AssertionError, "no pin"):
                    pi.linux_native_entries(root, "armv7")
                engine.write_bytes(b"other engine")
                with self.assertRaisesRegex(AssertionError, "differs from the pin"):
                    pi.linux_native_entries(root, "x86_64")
                engine.unlink()
                other = root / "other-engine"
                other.write_bytes(b"engine")
                other.chmod(0o700)
                engine.symlink_to(other)
                with self.assertRaisesRegex(AssertionError, "redirected"):
                    pi.linux_native_entries(root, "aarch64")
