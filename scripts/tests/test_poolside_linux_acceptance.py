"""Unit coverage for Poolside's Linux model and Docker fixtures."""
import hashlib
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_skill_coexistence import poolside, poolside_linux_acceptance


def bind(source, destination=None, *, writable=False):
    return {"Type": "bind", "Source": str(source), "Destination": str(destination or source),
            "RW": writable}


class PoolsideLinuxTest(unittest.TestCase):
    def test_native_fixture_requires_a_stream_and_prior_user_history(self):
        probe = poolside_linux_acceptance.NativeModel(["previous turn"])
        payload = {"model": poolside.MODEL, "stream": True,
                   "messages": [{"role": "user", "content": probe.prompt}]}
        with self.assertRaisesRegex(AssertionError, "conversation history"):
            probe.response(payload)
        payload["messages"].insert(0, {"role": "user", "content": "previous turn"})
        with self.assertRaisesRegex(AssertionError, "model transport"):
            probe.response(dict(payload, stream=False))
        self.assertEqual(probe.requests, 0)
        self.assertEqual(probe.response(payload), ({"content": probe.reply}, "stop"))
        self.assertEqual(probe.requests, 1)

    def test_only_gnu_release_architectures_are_listed(self):
        for machine, platform in (("x86_64", "linux/amd64"), ("aarch64", "linux/arm64")):
            release, artifact = poolside.linux_artifact(machine)
            self.assertEqual(release["native_args"], ["acp", "--sandbox", "required"])
            self.assertEqual(artifact["docker_platform"], platform)
        with self.assertRaises(AssertionError):
            poolside.linux_artifact("riscv64")

    def test_candidate_cannot_swap_or_add_a_helper(self):
        assets = poolside.LINUX_CONTRACT.parent
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            native = root / "pool-native"
            native.write_bytes(b"fixture")
            (root / "pool").write_bytes((assets / "launcher.py").read_bytes())
            native.chmod(0o700)
            (root / "pool").chmod(0o700)
            shutil.copyfile(assets / "mcp_bridge.py", root / "mcp_bridge.py")
            shutil.copyfile(assets.parent / "cortex-code/mcp_bridge.py", root / "shiju-stdio.py")
            artifact = {"native_sha256": hashlib.sha256(b"fixture").hexdigest()}
            self.assertEqual(len(poolside.candidate_digests(root, artifact)), 4)

            helper = root / "shiju-stdio.py"
            helper.unlink()
            helper.symlink_to(assets.parent / "cortex-code/mcp_bridge.py")
            with self.assertRaisesRegex(AssertionError, "digest mismatch"):
                poolside.candidate_digests(root, artifact)
            helper.unlink()
            helper.write_text("# replaced")
            with self.assertRaisesRegex(AssertionError, "digest mismatch"):
                poolside.candidate_digests(root, artifact)
            (root / "extra").touch()
            with self.assertRaisesRegex(AssertionError, "unexpected Poolside candidate files"):
                poolside.candidate_digests(root, artifact)

    def test_docker_bind_cannot_expose_writable_alias_or_docker_socket(self):
        workspace = Path("/fixture/workspace")
        skills = Path("/fixture/skills")
        socket_dir = Path("/run/user/1000/docker")
        socket = socket_dir / "docker.sock"
        required = [workspace, skills]
        mounts = [bind(workspace), bind(skills)]
        poolside.validate_linux_binds(mounts, required, socket)
        for alternative, reason in (
            ([bind(workspace, writable=True), bind(skills)], "read-only same-path"),
            (mounts + [bind(workspace.parent, "/alias", writable=True)], "writable alias"),
            (mounts + [bind(skills / "child", "/alias", writable=True)], "writable alias"),
            (mounts + [bind("/scratch", workspace / "child", writable=True)], "writable alias"),
            (mounts + [bind(socket_dir, "/runtime")], "host socket"),
        ):
            with self.subTest(reason=reason):
                with self.assertRaisesRegex(AssertionError, reason):
                    poolside.validate_linux_binds(alternative, required, socket)
