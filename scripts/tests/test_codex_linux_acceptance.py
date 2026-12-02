"""Static contract cases for the Codex Linux staging helper."""

import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "patches/acp-model-source/codex"
SPEC = importlib.util.spec_from_file_location("codex_linux_install", ASSETS / "install_linux.py")
INSTALL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INSTALL)


class CodexLinuxInstallContractTests(unittest.TestCase):
    def test_lock_requires_exact_archive_and_top_level_resolution_for_each_target(self):
        manifest = json.loads((ASSETS / "linux-engine.json").read_text())
        for architecture, target in manifest["targets"].items():
            with self.subTest(architecture=architecture):
                name = target["package"]
                key = "node_modules/" + name
                archives = {name: (target["version"], target["integrity"])}
                valid = {key: {"version": target["version"], "integrity": target["integrity"]}}
                INSTALL.verify_lock(valid, archives)
                for metadata in ({**valid[key], "version": "0.0.0"},
                                 {**valid[key], "integrity": "sha512-other"}):
                    with self.assertRaisesRegex(ValueError, "reviewed archive"):
                        INSTALL.verify_lock({key: metadata}, archives)
                nested = "node_modules/@openai/codex/" + key
                with self.assertRaisesRegex(ValueError, "reviewed archive"):
                    INSTALL.verify_lock({nested: valid[key]}, archives)
