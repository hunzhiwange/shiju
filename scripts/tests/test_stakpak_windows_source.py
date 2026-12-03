"""Offline preparation boundaries; these tests never invoke Cargo."""
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest import mock

ASSETS = Path(__file__).resolve().parents[2] / "patches/acp-model-source/stakpak"
spec = importlib.util.spec_from_file_location("stakpak_prepare_windows", ASSETS / "prepare_windows.py")
prepare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prepare)


class StakpakWindowsSourceTests(unittest.TestCase):
    def test_contract_pins_license_patches_and_disabled_candidate(self):
        contract = json.loads((ASSETS / "windows-source.json").read_text())
        self.assertEqual(contract["license"], "Apache-2.0")
        self.assertEqual(contract["revision"], "d3eba6f502a79b993b826ef3ab4065eec9e38dfa")
        self.assertFalse(contract["session_model"])
        self.assertFalse(contract["cli_local"])
        for name, expected in contract["patches"].items():
            self.assertEqual(hashlib.sha256((ASSETS / name).read_bytes()).hexdigest(), expected)

    def test_separate_model_pipe_pins_its_base_and_output(self):
        base = json.loads((ASSETS / "windows-source.json").read_text())
        overlay = json.loads((ASSETS / "windows-session-pipe.json").read_text())
        self.assertIn(overlay["after"], base["patches"])
        self.assertEqual(
            overlay["input_files"],
            {name: base["patched_files"][name] for name in overlay["output_files"]},
        )
        patch = (ASSETS / "windows-session-pipe.patch").read_bytes()
        self.assertEqual(hashlib.sha256(patch).hexdigest(), overlay["patch_sha256"])

    def test_extract_rejects_windows_aliases_links_and_duplicate_names_before_writing(self):
        for bad in ("source/../escape", "source/CON.txt", "source/a:stream", "source/a.",
                    "source/dir\\escape", "source/link"):
            with self.subTest(bad=bad), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                archive = root / "source.tar.gz"
                with tarfile.open(archive, "w:gz") as bundle:
                    first = tarfile.TarInfo("source/first")
                    first.size = 1
                    bundle.addfile(first, io.BytesIO(b"x"))
                    member = tarfile.TarInfo(bad)
                    if bad.endswith("link"):
                        member.type = tarfile.SYMTYPE
                        member.linkname = "first"
                    bundle.addfile(member)
                output = root / "out"
                output.mkdir()
                with self.assertRaises(ValueError):
                    prepare.extract(archive, output, "source")
                self.assertEqual(list(output.iterdir()), [])
        with tempfile.TemporaryDirectory() as temporary:
            archive = Path(temporary) / "source.tar.gz"
            with tarfile.open(archive, "w:gz") as bundle:
                bundle.addfile(tarfile.TarInfo("source/File"))
                bundle.addfile(tarfile.TarInfo("source/file"))
            with self.assertRaises(ValueError):
                prepare.extract(archive, Path(temporary), "source")

    def test_patch_cannot_inherit_parent_git_repository_or_config(self):
        with mock.patch.dict(os.environ, {"GIT_DIR": "/wrong", "GIT_WORK_TREE": "/wrong",
                                         "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "alias.apply",
                                         "GIT_CONFIG_VALUE_0": "!false"}), \
                mock.patch.object(prepare.subprocess, "run") as run:
            prepare.apply("/usr/bin/git", Path("/stage/source"), Path("/patch/fixed.patch"))
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            env = call.kwargs["env"]
            self.assertNotIn("GIT_DIR", env)
            self.assertNotIn("GIT_WORK_TREE", env)
            self.assertNotIn("GIT_CONFIG_COUNT", env)
            self.assertEqual(env["GIT_CEILING_DIRECTORIES"], "/stage")
            self.assertEqual(call.kwargs["cwd"], Path("/stage/source"))

    def test_existing_destination_is_never_merged(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            archive = root / "input"
            archive.write_bytes(b"placeholder")
            output = root / "candidate"
            output.mkdir()
            (output / "keep").write_text("keep")
            with self.assertRaises(ValueError):
                prepare.prepare(archive, output)
            self.assertEqual((output / "keep").read_text(), "keep")



class StakpakWindowsChatSourceTests(unittest.TestCase):
    def test_chat_initialization_pins_the_pipe_and_never_advertises_unimplemented_support(self):
        pipe = json.loads((ASSETS / "windows-session-pipe.json").read_text())
        chat = json.loads((ASSETS / "windows-initialization.json").read_text())
        self.assertEqual(chat["after"], "windows-session-pipe.patch")
        for name in ("libs/api/src/windows_model.rs", "cli/src/commands/acp/server.rs"):
            self.assertEqual(chat["input_files"][name], pipe["output_files"][name])
        self.assertEqual(chat["patch_sha256"], hashlib.sha256((ASSETS / "windows-initialization.patch").read_bytes()).hexdigest())
        self.assertEqual(chat["status"], "not_deployed")
        for capability in ("tools", "mcp", "skills", "restore"):
            self.assertFalse(chat["capabilities"][capability])
        self.assertEqual(chat["capabilities"]["model"], "host_selection_only")


if __name__ == "__main__":
    unittest.main()
