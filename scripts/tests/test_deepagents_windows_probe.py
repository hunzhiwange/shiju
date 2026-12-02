"""Unit coverage for the DeepAgents Windows candidate and gateway probe."""

from copy import deepcopy
import hashlib
import io
import json
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import deepagents
import verify_acp_windows as verifier


def rejection(reason, status=400):
    return HTTPError("", status, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": False, "commands": []}),
        rejection(deepagents.NO_ARTIFACT),
        json.dumps({"deepagents": {"command": "", "args": []}}),
        json.dumps({"deepagents": False}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in deepagents.SOURCES
        ]}),
        rejection(deepagents.NO_MODEL_SOURCE),
        rejection(deepagents.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=fixture"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    context._report = {}
    return context


class DeepAgentsWindowsProbeTests(unittest.TestCase):
    def test_both_architectures_check_the_production_gates(self):
        for arch in deepagents.TARGETS:
            with self.subTest(arch=arch), patch.dict("os.environ", {}, clear=True):
                context = make_context(arch, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{deepagents.FIRST_BLOCKER}$"):
                    deepagents.run(context)
                report = context._report["deepagents_candidate"]
                self.assertEqual(report["archives_checked"], {})
                self.assertTrue(report["gateway_rejections_observed"])
                self.assertEqual(context.request.call_count, 7)
                for request, source in zip(context.request.call_args_list[-2:], deepagents.SOURCES):
                    self.assertEqual(request.args, (
                        "/session/fixture/acp-model-source?directory=fixture",
                        {"agent": deepagents.AGENT, "selection": {"source": source}},
                    ))
                    self.assertEqual(request.kwargs, {"method": "PUT"})

    def test_http_error_requires_the_specific_install_rejection(self):
        replies = gateway_replies()
        replies[1] = rejection(deepagents.NO_ARTIFACT, 404)
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^deepagents_install_not_rejected$"):
                deepagents.run(context)
        context.new_session.assert_not_called()

    def test_stock_npm_fallback_is_detected(self):
        replies = gateway_replies()
        replies[2] = json.dumps({"deepagents": {
            "command": "npx.cmd", "args": ["-y", "deepagents-acp@0.1.42"],
        }})
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^deepagents_unreviewed_launch_advertised$"):
                deepagents.run(context)
        context.new_session.assert_not_called()

    def test_node_archive_and_entry_each_require_the_pinned_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / "node.zip"
            entry = b"fixture"
            with ZipFile(path, "w") as archive:
                archive.writestr("node.exe", entry)
            artifact = {
                "url": "https://example.invalid/node.zip",
                "size": path.stat().st_size,
                "sha256": verifier.sha256(path),
                "members": {"node.exe": hashlib.sha256(entry).hexdigest()},
            }
            deepagents.check_archive(verifier, root, "node", artifact)
            wrong_entry = deepcopy(artifact)
            wrong_entry["members"]["node.exe"] = "0" * 64
            with self.assertRaisesRegex(verifier.Failure, "^deepagents_candidate_node_member_digest_mismatch$"):
                deepagents.check_archive(verifier, root, "node", wrong_entry)
            path.write_bytes(b"\0" * artifact["size"])
            with self.assertRaisesRegex(verifier.Failure, "^deepagents_candidate_input_digest_mismatch$"):
                deepagents.check_archive(verifier, root, "node", artifact)


class DeepAgentsWindowsOverlayTests(unittest.TestCase):
    def setUp(self):
        source = verifier.ROOT / "patches/acp-model-source/deepagents/apply-linux.py"
        self.apply_projection = runpy.run_path(str(source))["apply_projection"]
        self.cli = (
            'title: formatToolCallTitle(toolCall.name, toolCall.args),\n\t\t\t\t\tkind:\n'
            'if (optionId === "allow-always") {\n'
        )
        self.mcp = (
            'if (!servers.length) return [];\n'
            '  signal?.throwIfAborted();\n'
            'const server = { name, command, args };\n'
            'const nameForModel = server.name + "__" + name;\n'
            'if (!allowedTool(policy, name, nameForModel)) continue;\n'
            'name, arguments: args }, config.signal);\n'
        )

    def stage(self, root):
        dist = root / "dist"
        dist.mkdir()
        for name, source in {"cli.js": self.cli, "shiju-mcp.mjs": self.mcp}.items():
            (dist / name).write_bytes(source.encode("utf-8"))
        return dist

    def test_overlay_rejects_the_unreviewed_entry(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            dist = self.stage(root)
            with self.assertRaisesRegex(RuntimeError, "reviewed v5 files"):
                self.apply_projection(root, "win32")
            self.assertEqual((dist / "cli.js").read_bytes(), self.cli.encode("utf-8"))

    def test_overlay_routes_windows_through_host_projection_and_rejects_cached_approval(self):
        v5 = {name: hashlib.sha256(source.encode("utf-8")).hexdigest()
              for name, source in {"cli.js": self.cli, "shiju-mcp.mjs": self.mcp}.items()}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            dist = self.stage(root)
            with patch.dict(self.apply_projection.__globals__, V5=v5):
                self.apply_projection(root, "win32")
            cli = (dist / "cli.js").read_text(encoding="utf-8")
            mcp = (dist / "shiju-mcp.mjs").read_text(encoding="utf-8")
            self.assertIn('process.platform === "win32" && session.mcpTools?.has(toolCall.name)', cli)
            self.assertIn('session.mcpTools?.has(toolCall.name)) return "reject";', cli)
            self.assertIn('process.platform === "win32") return linuxSelection(servers);', mcp)
            self.assertIn('request.server.url) return runProjectedMcp(request, signal);', mcp)
            self.assertIn('callId: config.toolCall.id', mcp)

    def test_windows_skills_accept_snapshot_directories_and_keep_mounts_flat(self):
        patch_root = verifier.ROOT / "patches/acp-model-source/deepagents"
        projection = runpy.run_path(str(patch_root / "apply-linux.py"))
        windows = runpy.run_path(str(patch_root / "apply-windows.py"))
        source = (patch_root / "skills.mjs").read_text(encoding="utf-8")
        skills = windows["windows_skills"](source, projection["replace"])
        self.assertIn("if (!(await fs.lstat(root)).isDirectory())", skills)
        self.assertIn("if (entry.isDirectory() && !mountedRoots.includes(root))", skills)
        self.assertIn("await fs.realpath(root) !== target", skills)
        self.assertIn("const content = await readText(file);", skills)
        self.assertIn("const root = path.resolve(source);", skills)
