"""Unit coverage for the Claude Windows candidate and gateway gates."""

from contextlib import contextmanager
import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import claude
import verify_acp_windows as verifier


def rejection(reason):
    return HTTPError("", 400, "", {}, io.BytesIO(json.dumps({"error": reason}).encode()))


def gateway_replies():
    return [
        json.dumps({"supported": True, "commands": []}),
        json.dumps({claude.AGENT: {"command": "/fixture/node.exe", "args": []}}),
        json.dumps({claude.AGENT: True}),
        json.dumps({"connected": False, "model_source_capabilities": [
            {"source": source, "status": "unsupported", "reason": "unsupported_cli"}
            for source in claude.SOURCES
        ]}),
        rejection(claude.NO_MODEL_SOURCE),
        rejection(claude.NO_MODEL_SOURCE),
    ]


def make_context(architecture, replies):
    context = verifier.Context.__new__(verifier.Context)
    context.architecture = architecture
    context.query = "?directory=workspace"
    context.request = Mock(side_effect=replies)
    context.new_session = Mock(return_value="fixture")
    context.root = Path.cwd()
    context._report = {}
    return context


class ClaudeWindowsProbeTests(unittest.TestCase):
    def setUp(self):
        self.actual_verify = claude.verify_installed_runtime
        self.install = self.enterContext(patch.object(claude, "install_runtime",
                                                       return_value={"success": True, "steps": []}))
        self.verify_install = self.enterContext(patch.object(claude, "verify_installed_runtime",
                                                              return_value=Path.cwd()))

    def test_reviewed_architectures_install_but_reject_model_sources(self):
        for architecture in ("x64", "arm64"):
            with self.subTest(architecture=architecture), patch.dict("os.environ", {}, clear=True):
                context = make_context(architecture, gateway_replies())
                with self.assertRaisesRegex(verifier.Failure, f"^{claude.FIRST_BLOCKER}$"):
                    claude.run(context)
                self.assertEqual(context.request.call_count, 6)
                self.assertEqual(self.install.call_count, 2)
                self.install.reset_mock()
                for call, source in zip(context.request.call_args_list[-2:], claude.SOURCES):
                    selection = {"source": source}
                    if source == "session_model":
                        selection["model"] = claude.FIXTURE_MODEL
                    self.assertEqual(call.args, (
                        "/session/fixture/acp-model-source?directory=workspace",
                        {"agent": claude.AGENT, "selection": selection},
                    ))
                    self.assertEqual(call.kwargs, {"method": "PUT"})
                self.assertFalse(context._report["claude_candidate"]["archives_checked"])
                self.assertTrue(context._report["claude_candidate"]["installation"]["idempotent"])

    def test_npx_entry_is_detected_before_model_selection(self):
        self.verify_install.side_effect = self.actual_verify
        replies = gateway_replies()
        replies[1] = json.dumps({claude.AGENT: {
            "command": "npx", "args": ["-y", "@agentclientprotocol/claude-agent-acp@^0.26.0"],
        }})
        context = make_context("x64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^claude_installed_launch_identity_mismatch$"):
                claude.run(context)
        context.new_session.assert_not_called()

    def test_successful_session_model_selection_is_detected(self):
        replies = gateway_replies()
        replies[-1] = "{}"
        context = make_context("arm64", replies)
        with patch.dict("os.environ", {}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^claude_session_model_not_rejected$"):
                claude.run(context)

    def test_stock_install_cannot_advertise_verified_model_identity(self):
        for field, value in (("verified_cli_release", "0.26.0"),
                             ("verified_platform", "Darwin arm64")):
            with self.subTest(field=field), patch.dict("os.environ", {}, clear=True):
                replies = gateway_replies()
                replies[3] = json.dumps({**json.loads(replies[3]), field: value})
                context = make_context("arm64", replies)
                with self.assertRaisesRegex(verifier.Failure, "^claude_unreviewed_identity_advertised$"):
                    claude.run(context)
                context.new_session.assert_not_called()

    def test_stock_probe_requires_archives(self):
        context = make_context("x64", [])
        with patch.dict("os.environ", {claude.STOCK_NODE_ENV: "node.exe"}, clear=True):
            with self.assertRaisesRegex(verifier.Failure, "^claude_stock_requires_pinned_archives$"):
                claude.run(context)
        context.request.assert_not_called()

    def test_effort_candidate_rejects_conversion_and_wrong_engine_architecture(self):
        contract = json.loads((verifier.ROOT / claude.CONTRACT).read_text(encoding="utf-8"))
        for field, value in (
            ("protocols", ["converted_chat", "native_messages"]),
            ("engine", contract["x86_64"]["candidate"]["effort"]["engine"]),
        ):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                path = root / claude.CONTRACT
                path.parent.mkdir(parents=True)
                candidate = contract["aarch64"]["candidate"]["effort"]
                changed = dict(candidate, **{field: value})
                arm = dict(contract["aarch64"], candidate={
                    **contract["aarch64"]["candidate"], "effort": changed,
                })
                path.write_text(json.dumps(dict(contract, aarch64=arm)), encoding="utf-8")
                checks = SimpleNamespace(ROOT=root, check=verifier.check)
                with self.assertRaisesRegex(verifier.Failure, "^claude_candidate_route_or_identity_changed$"):
                    claude.candidate_artifacts(checks, "arm64")

    def test_candidate_archive_rejects_same_size_tamper(self):
        original = b"fixture"
        artifact = {"url": "https://example.invalid/fixture.tgz", "size": len(original),
                    "sha256": hashlib.sha256(original).hexdigest()}
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary).resolve()
            archive = directory / "fixture.tgz"
            archive.write_bytes(original)
            claude.check_archives(verifier, directory, [artifact])
            archive.write_bytes(b"changed")
            with self.assertRaisesRegex(verifier.Failure, "^claude_candidate_archive_digest_mismatch$"):
                claude.check_archives(verifier, directory, [artifact])

    def test_engine_extraction_rejects_links_and_digest_mismatch(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            archive_path = directory / "sdk.tgz"
            entry = directory / "cli.js"
            artifact = {"url": "https://example.invalid/sdk.tgz",
                        "files": {"cli.js": hashlib.sha256(b"fixed").hexdigest()}}
            member = tarfile.TarInfo("package/cli.js")
            member.type = tarfile.SYMTYPE
            member.linkname = "other.js"
            with tarfile.open(archive_path, "w:gz") as archive:
                archive.addfile(member)
            with self.assertRaisesRegex(verifier.Failure, "^claude_stock_engine_archive_layout_mismatch$"):
                claude.extract_engine(verifier, directory, artifact, entry)
            self.assertFalse(entry.exists())

            write_archive(archive_path, "cli.js", b"wrong")
            with self.assertRaisesRegex(verifier.Failure, "^claude_stock_engine_digest_mismatch$"):
                claude.extract_engine(verifier, directory, artifact, entry)

    def test_package_inventory_records_transitive_lock_gap_without_executing_scripts(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            artifact = write_package(directory)
            claude.check_archives(verifier, directory.resolve(), [artifact])
            report = claude.inspect_package(verifier, directory, artifact)
            self.assertEqual(report["declared_dependencies"]["dependencies"], {"fixture-sdk": "^1.0.0"})
            self.assertEqual(report["declared_dependencies"]["optionalDependencies"], {})
            self.assertFalse(report["dependency_lock_complete"])
            self.assertEqual(report["files"], artifact["files"])

    def test_package_inventory_rejects_version_and_file_identity_drift(self):
        for field, value, reason in (
            ("version", "9.0.0", "package_identity_mismatch"),
            ("files", {"dist/index.js": "0" * 64}, "file_digest_mismatch"),
        ):
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                artifact = write_package(directory)
                artifact[field] = value
                with self.assertRaisesRegex(verifier.Failure, f"^claude_candidate_{reason}$"):
                    claude.inspect_package(verifier, directory, artifact)

    def test_package_inventory_rejects_windows_aliases_and_link_members(self):
        for name, link, reason in (
            ("package/../escape.js", False, "path"),
            ("package/dist\\escape.js", False, "path"),
            ("package/dist/index.js:stream", False, "path"),
            ("package/CON.js", False, "path"),
            ("package/dist/index.js.", False, "path"),
            ("package/dist/INDEX.js", False, "layout"),
            ("package/link.js", True, "layout"),
        ):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                artifact = write_package(directory, extra=(name, link))
                with self.assertRaisesRegex(verifier.Failure, f"^claude_candidate_package_{reason}_invalid$"):
                    claude.inspect_package(verifier, directory, artifact)

    def test_package_inventory_rejects_malformed_dependency_declarations(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            artifact = write_package(directory, dependencies={"fixture-sdk": 1})
            with self.assertRaisesRegex(verifier.Failure, "^claude_candidate_dependencies_invalid$"):
                claude.inspect_package(verifier, directory, artifact)

    def test_stock_engine_versions_use_native_job_and_private_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary).resolve()
            node = directory / "node.exe"
            node.write_bytes(b"node")
            legacy = write_archive(directory / "sdk.tgz", "cli.js", b"legacy")
            effort = write_archive(directory / "engine.tgz", "claude.exe", b"effort")
            commands = []
            stdout = ("v24.22.3", "2.1.96 (Claude Code)", "2.1.119 (Claude Code)")
            private = directory / "Claude stock engine"
            env = {"HOME": str(private / "home"), "USERPROFILE": str(private / "home"),
                   "SystemRoot": str(directory / "Windows")}

            @contextmanager
            def native_process(command, cwd, process_env, log, report):
                self.assertEqual(cwd, private)
                self.assertEqual(process_env["HOME"], env["HOME"])
                self.assertEqual(process_env["PATH"], str(directory / "Windows" / "System32"))
                log.write_text(stdout[len(commands)], encoding="utf-8")
                commands.append(command)
                yield SimpleNamespace(handle=1, wait=lambda timeout: 0), None
                report.update(remaining_processes=0, process_exit_code=0)

            pe = Mock(return_value="arm64")
            checks = SimpleNamespace(check=verifier.check, linked=verifier.linked,
                                     sha256=verifier.sha256, pe_architecture=pe,
                                     native_architecture=Mock(return_value="arm64"),
                                     native_process=native_process,
                                     private_environment=Mock(return_value=dict(env)))
            context = SimpleNamespace(architecture="arm64", root=directory)
            report = {}
            claude.check_stock_versions(context, checks, directory, node, legacy, effort, report)
            self.assertEqual(commands, [
                [str(node), "--version"],
                [str(node), str(private / "cli.js"), "--version"],
                [str(private / "claude.exe"), "--version"],
            ])
            self.assertEqual([row["version"] for row in report.values()],
                             ["24.22.3", "2.1.96", "2.1.119"])
            self.assertTrue(all(row["architecture"] == "arm64" and row["remaining_processes"] == 0
                                for row in report.values()))
            self.assertEqual([call.args[0] for call in pe.call_args_list],
                             [node, private / "claude.exe"])


def write_archive(path, name, payload):
    member = tarfile.TarInfo(f"package/{name}")
    member.size = len(payload)
    with tarfile.open(path, "w:gz") as archive:
        archive.addfile(member, io.BytesIO(payload))
    return {"url": f"https://example.invalid/{path.name}",
            "files": {name: hashlib.sha256(payload).hexdigest()}}


def write_package(directory, *, extra=None, dependencies=None):
    metadata = {"name": "fixture-adapter", "version": "1.0.0",
                "dependencies": {"fixture-sdk": "^1.0.0"} if dependencies is None else dependencies,
                "scripts": {"postinstall": "must-never-run"}}
    files = {"package.json": json.dumps(metadata).encode(), "dist/index.js": b"// fixture"}
    path = directory / "fixture.tgz"
    with tarfile.open(path, "w:gz") as archive:
        for name, payload in files.items():
            member = tarfile.TarInfo("package/" + name)
            member.size = len(payload)
            archive.addfile(member, io.BytesIO(payload))
        if extra:
            member = tarfile.TarInfo(extra[0])
            if extra[1]:
                member.type = tarfile.SYMTYPE
                member.linkname = "dist/index.js"
            archive.addfile(member)
    return {"url": "https://example.invalid/fixture.tgz", "size": path.stat().st_size,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "package": metadata["name"], "version": metadata["version"],
            "files": {name: hashlib.sha256(payload).hexdigest() for name, payload in files.items()}}
