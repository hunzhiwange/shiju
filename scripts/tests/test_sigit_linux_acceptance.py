"""Keep the Linux HTTP projection out of the macOS stdio probe."""
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from acp_skill_coexistence import sigit


class SigitLinuxAcceptanceTests(unittest.TestCase):
    @patch.dict(os.environ, {"ACP_SIGIT_REVIEWED_DIR": "/fixture/v6"})
    @patch.object(sigit.platform, "system", return_value="Linux")
    @patch.object(sigit.platform, "machine", return_value="aarch64")
    @patch.object(sigit.subprocess, "run")
    def test_generic_stdio_probe_rejects_linux_before_starting_any_process(
        self, run, _machine, _system,
    ):
        with self.assertRaisesRegex(AssertionError, "dedicated .* --agent sigit"):
            sigit.launch({})
        run.assert_not_called()
