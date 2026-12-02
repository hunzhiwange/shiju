import struct
import tempfile
import unittest
from pathlib import Path

from install_linux_native import verify_entry


class JunieLinuxEntryTests(unittest.TestCase):
    def test_accepts_private_native_launcher_on_both_targets(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / "junie"
            for machine in (62, 183):
                with self.subTest(machine=machine):
                    entry.write_bytes(b"\x7fELF\x02\x01\x01" + bytes(11) + struct.pack("<H", machine))
                    entry.chmod(0o700)
                    verify_entry(entry, machine)

    def test_rejects_wrong_architecture_truncation_and_missing_execute_bit(self):
        with tempfile.TemporaryDirectory() as directory:
            entry = Path(directory) / "junie"
            native = b"\x7fELF\x02\x01\x01" + bytes(11) + struct.pack("<H", 62)
            for payload, machine, mode in (
                (native, 183, 0o700), (native[:19], 62, 0o700), (native, 62, 0o600),
            ):
                with self.subTest(size=len(payload), machine=machine, mode=mode):
                    entry.write_bytes(payload)
                    entry.chmod(mode)
                    with self.assertRaisesRegex(ValueError, "Unexpected Junie Linux launcher"):
                        verify_entry(entry, machine)
