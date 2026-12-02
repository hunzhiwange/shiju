"""Unit tests for the Corust staging preflight without invoking the ACP binary."""

import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

INSTALLER = (Path(__file__).resolve().parents[2]
             / "patches/acp-model-source/corust-agent/install_linux.py")
SPEC = importlib.util.spec_from_file_location("corust_linux_install", INSTALLER)
INSTALL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INSTALL)


class CorustLinuxInstallerTests(unittest.TestCase):
    def test_old_or_unknown_glibc_is_rejected_before_staging(self):
        for version in ("glibc 2.35", "glibc 2.9", "glibc invalid", None):
            with (self.subTest(version=version), tempfile.TemporaryDirectory() as root,
                  patch.object(INSTALL.platform, "system", return_value="Linux"),
                  patch.object(INSTALL.platform, "machine", return_value="x86_64"),
                  patch.object(INSTALL.os, "confstr", return_value=version)):
                stage = Path(root) / "stage"
                with self.assertRaisesRegex(ValueError, "requires glibc 2.39 or newer"):
                    INSTALL.install_native(Path(root) / "not-downloaded", stage)
                self.assertFalse(stage.exists())

    def test_arm64_is_rejected_before_reading_an_x86_archive(self):
        with (tempfile.TemporaryDirectory() as root,
              patch.object(INSTALL.platform, "system", return_value="Linux"),
              patch.object(INSTALL.platform, "machine", return_value="aarch64")):
            stage = Path(root) / "stage"
            with self.assertRaisesRegex(ValueError, "no reviewed archive"):
                INSTALL.install_native(Path(root) / "not-downloaded", stage)
            self.assertFalse(stage.exists())

    def test_supported_glibc_still_requires_the_pinned_archive_digest(self):
        for version in ("glibc 2.39", "glibc 2.40"):
            with (self.subTest(version=version), tempfile.TemporaryDirectory() as root,
                  patch.object(INSTALL.platform, "system", return_value="Linux"),
                  patch.object(INSTALL.platform, "machine", return_value="x86_64"),
                  patch.object(INSTALL.os, "confstr", return_value=version)):
                archive = Path(root) / "archive"
                archive.write_bytes(b"unreviewed archive")
                stage = Path(root) / "stage"
                with self.assertRaisesRegex(ValueError, "archive checksum mismatch"):
                    INSTALL.install_native(archive, stage)
                self.assertFalse(stage.exists())
