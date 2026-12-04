"""Fixed Harn source preparation; these tests never invoke Cargo."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
from shutil import copytree
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'patches/acp-model-source/harn'
SPEC = importlib.util.spec_from_file_location('harn_linux_builder', ASSETS / 'build_linux.py')
builder = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(builder)


def fixture_engine(section_name=b".text", machine=183):
    names = b"\0.shstrtab\0" + section_name + b"\0"
    section_start = builder.ELF_HEADER.size
    name_start = section_start + 3 * builder.SECTION_HEADER.size
    header = builder.ELF_HEADER.pack(b"\x7fELF\x02\x01\x01", 3, machine, 1, 0, 0,
                                     section_start, 0, section_start, 0, 0,
                                     builder.SECTION_HEADER.size, 3, 1)
    null = bytes(builder.SECTION_HEADER.size)
    strings = builder.SECTION_HEADER.pack(1, 3, 0, 0, name_start, len(names), 0, 0, 1, 0)
    contents = builder.SECTION_HEADER.pack(11, 1, 0, 0, name_start + len(names), 1, 0, 0, 1, 0)
    return header + null + strings + contents + names + b"\0"


class HarnLinuxBuildTests(unittest.TestCase):
    def test_prepare_only_preserves_source_without_cargo_or_version_probes(self):
        contract = json.loads((ASSETS / 'linux.json').read_text())
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'prepared'
            def prepare(stage, manifest, archive):
                self.assertEqual(manifest, contract)
                (stage / 'prepare-receipt.json').write_text('{"compiled":false}')
                source = stage / ('harn-' + contract['source_revision'])
                source.mkdir()
                return source
            with (patch.object(builder.platform, 'system', return_value='Linux'),
                  patch.object(builder.platform, 'machine', return_value='aarch64'),
                  patch.object(builder.os, 'geteuid', return_value=1000),
                  patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
                  patch.object(builder, 'prepare', side_effect=prepare),
                  patch.object(builder.subprocess, 'run') as command):
                builder.build(output, prepare_only=True)
            command.assert_not_called()
            self.assertTrue((output / ('harn-' + contract['source_revision'])).is_dir())
            self.assertEqual(json.loads((output / 'prepare-receipt.json').read_text()), {'compiled': False})

    def test_changed_unix_patch_is_rejected_before_unpack_or_commands(self):
        contract = json.loads((ASSETS / 'linux.json').read_text())
        contract['unix_relay_patch_sha256'] = '0' * 64
        with (tempfile.TemporaryDirectory() as directory,
            patch.object(builder, 'unpack') as unpack,
            patch.object(builder.subprocess, 'run') as command,
        ):
            with self.assertRaisesRegex(ValueError, 'linux-unix-relay.patch'):
                builder.prepare(Path(directory), contract)
            unpack.assert_not_called()
            command.assert_not_called()

    def test_failed_patch_does_not_publish_a_prepared_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'prepared'
            with (patch.object(builder.platform, 'system', return_value='Linux'),
                  patch.object(builder.platform, 'machine', return_value='x86_64'),
                  patch.object(builder.os, 'geteuid', return_value=1000),
                  patch.object(builder.os, 'confstr', return_value='glibc 2.35'),
                  patch.object(builder, 'prepare', side_effect=ValueError('patch mismatch'))):
                with self.assertRaisesRegex(ValueError, 'patch mismatch'):
                    builder.build(output, prepare_only=True)
            self.assertFalse(output.exists())


@unittest.skipUnless(os.name == "posix", "Harn review requires Unix file metadata")
class HarnLinuxReviewTests(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location("harn_linux_review", ASSETS / "review_linux_candidates.py")
        self.reviewer = importlib.util.module_from_spec(spec)
        with patch.dict(sys.modules, {"build_linux": builder}):
            spec.loader.exec_module(self.reviewer)
        self.contract = json.loads((ASSETS / "linux.json").read_text())

    def pair(self, root):
        first, second = root / "first", root / "second"
        first.mkdir(mode=0o700)
        for name in self.contract["files"]:
            value = name.encode()
            (first / name).write_bytes(value)
            self.contract["files"][name] = hashlib.sha256(value).hexdigest()
        engine = fixture_engine()
        (first / "harn-native").write_bytes(engine)
        for name in ("LICENSE-APACHE", "LICENSE-MIT"):
            (first / name).write_text(name)
        receipt = {key: self.contract[key] for key in builder.RECIPE_FIELDS}
        receipt.update(target="aarch64-unknown-linux-gnu", engine_sha256=hashlib.sha256(engine).hexdigest(),
                       toolchain_sha256={"cargo": "a" * 64, "rustc": "b" * 64})
        (first / "build-receipt.json").write_text(json.dumps(receipt))
        for path in first.iterdir():
            path.chmod(0o700 if path.name in ("harn", "harn-native") else 0o600)
        copytree(first, second)
        return first, second

    def test_review_yields_independent_file_pins_without_approving_capabilities(self):
        with tempfile.TemporaryDirectory() as directory:
            first, second = self.pair(Path(directory))
            before = json.dumps(self.contract)
            pins = self.reviewer.review(first, second, self.contract)
            self.assertEqual(pins["reviewed_engine_sha256"]["aarch64-unknown-linux-gnu"],
                             builder.sha256(first / "harn-native"))
            self.assertEqual(set(pins), {"reviewed_engine_sha256", "reviewed_prebuilt_files"})
            self.assertEqual(json.dumps(self.contract), before)
            with self.assertRaisesRegex(ValueError, "independent bundle"):
                self.reviewer.review(first, first, self.contract)

    def test_review_rejects_different_bytes_insecure_modes_and_old_recipe(self):
        with tempfile.TemporaryDirectory() as directory:
            first, second = self.pair(Path(directory))
            license_path = second / "LICENSE-MIT"
            license_path.chmod(0o664)
            with self.assertRaisesRegex(ValueError, "metadata"):
                self.reviewer.review(first, second, self.contract)
            license_path.chmod(0o600)
            license_path.write_text("modified")
            with self.assertRaisesRegex(ValueError, "builds differ"):
                self.reviewer.review(first, second, self.contract)
            receipt = second / "build-receipt.json"
            fields = json.loads(receipt.read_text())
            fields.pop("build_recipe")
            receipt.write_text(json.dumps(fields))
            with self.assertRaisesRegex(ValueError, "fixed build recipe"):
                self.reviewer.review(first, second, self.contract)


class HarnLinuxReproducibleBuildTests(unittest.TestCase):
    def test_engine_review_rejects_residual_debug_and_wrong_target(self):
        with tempfile.TemporaryDirectory() as directory:
            engine = Path(directory) / "harn"
            target = "aarch64-unknown-linux-gnu"
            engine.write_bytes(fixture_engine())
            builder.verify_engine(engine, target)
            for section in (b".debug_info", b".zdebug_line", b".gnu_debuglink"):
                with self.subTest(section=section):
                    engine.write_bytes(fixture_engine(section))
                    with self.assertRaisesRegex(ValueError, "Debug sections remain"):
                        builder.verify_engine(engine, target)
            engine.write_bytes(fixture_engine(machine=62))
            with self.assertRaisesRegex(ValueError, "type or architecture"):
                builder.verify_engine(engine, target)

    def test_build_path_audit_catches_a_path_split_across_blocks(self):
        with tempfile.TemporaryDirectory() as directory:
            stage = Path(directory)
            path = stage / "harn"
            path.write_bytes(b"X" * 65534 + os.fsencode(stage))
            with self.assertRaisesRegex(ValueError, "Private build path"):
                builder.reject_build_path(path, stage)
            path.write_bytes(b"/build/shiju-harn")
            builder.reject_build_path(path, stage)

    def test_build_environment_maps_source_and_cache_without_inheriting_flags(self):
        if os.name != "posix":
            self.skipTest("build environment requires a Unix account")
        with tempfile.TemporaryDirectory() as directory:
            stage = Path(directory).resolve()
            contract = json.loads((ASSETS / "linux.json").read_text())
            source = stage / "source"
            source.mkdir()
            target = "aarch64-unknown-linux-gnu"
            with (patch.dict(os.environ, {"RUSTFLAGS": "ambient", "CARGO_HOME": "/external",
                                          "CARGO_PROFILE_DEV_DEBUG": "2",
                                          "CARGO_PROFILE_DEV_STRIP": "none"}),
                  patch.object(builder, "trusted_tool", side_effect=lambda path: path),
                  patch.object(builder, "sha256", return_value="1" * 64),
                  patch.object(builder.subprocess, "check_output",
                               return_value=f"release: 1.99.1\nhost: {target}\n")):
                _, _, env, _ = builder.build_environment(stage, source, contract, target)
            self.assertNotIn("RUSTFLAGS", env)
            self.assertEqual(env["CARGO_HOME"], str(stage / "cargo-home"))
            self.assertEqual(env["CARGO_PROFILE_DEV_DEBUG"], "0")
            self.assertEqual(env["CARGO_PROFILE_DEV_STRIP"], "debuginfo")
            self.assertEqual(env["CARGO_ENCODED_RUSTFLAGS"],
                             f"--remap-path-prefix={stage}=/build/shiju-harn")
            self.assertIn(f"-ffile-prefix-map={stage}=/build/shiju-harn", env["CFLAGS"])
            self.assertEqual(env["CFLAGS"], env["CXXFLAGS"])

    @unittest.skipUnless(os.name == "posix", "Harn packaging requires Unix modes")
    def test_build_publishes_private_modes_under_default_group_write_umask(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            assets = root / "assets"
            assets.mkdir()
            contract = json.loads((ASSETS / "linux.json").read_text())
            for name in ("skills.patch", "linux-launcher.patch", "launcher.py", "agent.harn", "shiju_stdio.py"):
                (assets / name).write_text(name)
            contract["patch_sha256"] = builder.sha256(assets / "skills.patch")
            contract["launcher_patch_sha256"] = builder.sha256(assets / "linux-launcher.patch")
            contract["files"] = {
                "harn": builder.sha256(assets / "launcher.py"),
                "agent.harn": builder.sha256(assets / "agent.harn"),
                "shiju_stdio.py": builder.sha256(assets / "shiju_stdio.py"),
            }
            (assets / "linux.json").write_text(json.dumps(contract))

            def prepare(stage, _contract, _archive):
                source = stage / "source"
                source.mkdir()
                for name in ("LICENSE-MIT", "LICENSE-APACHE"):
                    (source / name).write_text(name)
                return source

            def fake_build_environment(stage, _source, _contract, target):
                output = stage / "cargo-target"
                engine = output / target / "debug/harn"
                engine.parent.mkdir(parents=True)
                engine.write_bytes(fixture_engine())
                return Path("/fixture/cargo"), output, {}, {"cargo": "a" * 64, "rustc": "b" * 64}

            previous = os.umask(0o002)
            try:
                with (patch.object(builder, "PATCHES", assets),
                      patch.object(builder.platform, "system", return_value="Linux"),
                      patch.object(builder.platform, "machine", return_value="aarch64"),
                      patch.object(builder.os, "geteuid", return_value=1000),
                      patch.object(builder.os, "confstr", return_value="glibc 2.35"),
                      patch.object(builder, "prepare", side_effect=prepare),
                      patch.object(builder, "build_environment", side_effect=fake_build_environment),
                      patch.object(builder.subprocess, "run")):
                    builder.build(root / "runtime")
            finally:
                os.umask(previous)
            bundle = root / "runtime"
            self.assertEqual(bundle.stat().st_mode & 0o777, 0o700)
            for path in bundle.iterdir():
                mode = 0o700 if path.name in ("harn", "harn-native") else 0o600
                self.assertEqual(path.stat().st_mode & 0o777, mode, path.name)
