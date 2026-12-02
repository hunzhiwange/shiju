"""Exercise AutoHand's Windows probe without a gateway or vendor executable."""

import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from acp_windows import autohand
import verify_acp_windows as verifier


def context_with_sources(*, rejected=True, cli_local_confirmed=True):
    context = verifier.Context.__new__(verifier.Context)
    context.query = "?directory=fixture"
    context.new_session = Mock(return_value="fixture")
    rejection = HTTPError("", 400, "", {}, io.BytesIO(json.dumps({
        "error": autohand.NO_MODEL_SOURCE,
    }).encode()))
    context.request = Mock(side_effect=[
        json.dumps({"model_source_capabilities": [
            {"source": "cli_local", "status": "supported"},
            {"source": "session_model", "status": "unsupported", "reason": "unsupported_cli"},
        ]}),
        json.dumps({"selected_model": {"source": "cli_local"} if cli_local_confirmed else None}),
        rejection if rejected else "{}",
    ])
    return context


class AutoHandWindowsProbeTests(unittest.TestCase):
    def test_install_rejects_tampering_and_restores_entry_on_both_architectures(self):
        image = b"native fixture"
        for architecture, target in (("x64", "x86_64"), ("arm64", "aarch64")):
            with self.subTest(architecture=architecture), tempfile.TemporaryDirectory() as directory:
                context = verifier.Context.__new__(verifier.Context)
                context.architecture = architecture
                context.root = Path(directory).resolve()
                context.env = {"LOCALAPPDATA": str(context.root)}
                context._report = {}
                entry = (context.root / "shiju/acp-runtime/windows"
                         / f"autohand-{autohand.VERSION}-{target}" / "autohand.exe")

                def request(route, method=None):
                    if route == autohand.INSTALL:
                        return json.dumps({"supported": True, "commands": []})
                    if route == autohand.DEFAULTS:
                        return json.dumps({"autohand": {
                            "command": str(entry) if entry.exists() else "",
                            "args": ["--acp"] if entry.exists() else [],
                            "env": autohand.OPTIONAL_INSTALL_ENV,
                        }})
                    if route == autohand.INSTALLED:
                        return json.dumps({"autohand": entry.read_bytes() == image})
                    self.assertEqual((route, method), (autohand.INSTALL_REPORT, "POST"))
                    if not entry.exists():
                        entry.parent.mkdir(parents=True)
                        entry.write_bytes(image)
                        return json.dumps({"success": True, "steps": ["发布托管运行时"]})
                    if entry.read_bytes() == image:
                        return json.dumps({"success": True, "steps": []})
                    return json.dumps({
                        "success": False, "message": "Windows ACP artifact checksum mismatch",
                    })

                contract_path = (verifier.ROOT / "crates/libs/acp-agent-registry/src/managed_runtime"
                                 / "windows/autohand.json")
                contract = json.loads(contract_path.read_text(encoding="utf-8"))[target]
                digest = contract["files"]["autohand.exe"]
                context.request = Mock(side_effect=request)
                with (patch.object(verifier, "pe_architecture", return_value=architecture),
                      patch.object(verifier, "sha256", return_value=digest)):
                    autohand.verify_install(context, verifier)
                self.assertEqual(entry.read_bytes(), image)
                self.assertEqual(context._report["autohand_install"]["entry_sha256"], digest)
                self.assertEqual(context.request.call_count, 9)

    def test_install_and_local_selection_do_not_pass_deep_acceptance(self):
        context = context_with_sources()
        with (
            patch.object(autohand, "verify_install") as install,
            patch.object(autohand, "verify_native_diagnostics") as diagnostics,
            patch.object(autohand, "verify_cli_local_turn") as turn,
            self.assertRaisesRegex(
                verifier.Failure, "^autohand_windows_reviewed_session_model_unavailable$",
            ),
        ):
            autohand.run(context)
        install.assert_called_once_with(context, verifier)
        diagnostics.assert_called_once_with(context, verifier, install.return_value)
        turn.assert_called_once_with(context, verifier, install.return_value, "fixture")
        route = "/session/fixture/acp-model-source" + context.query
        for selection in (
            {"source": "cli_local"},
            {"source": "session_model", "model": "coexistence-fixture/selected-model"},
        ):
            context.request.assert_any_call(
                route, {"agent": "autohand", "selection": selection},
                method="PUT",
            )

    def test_unconfirmed_cli_local_selection_stops_before_session_model(self):
        context = context_with_sources(cli_local_confirmed=False)
        with self.assertRaisesRegex(verifier.Failure, "^autohand_cli_local_selection_not_confirmed$"):
            autohand.verify_sources(context, verifier.check)
        self.assertEqual(context.request.call_count, 2)

    def test_hidden_session_model_still_rejects_direct_selection(self):
        context = context_with_sources(rejected=False)
        with self.assertRaisesRegex(verifier.Failure, "^autohand_session_model_not_rejected$"):
            autohand.verify_sources(context, verifier.check)

    def test_code_mode_observation_requires_the_exact_prompt_and_both_entries(self):
        probe = autohand.CodeModeModel("fixture-prompt", "fixture-answer", "private.txt", "private-marker")
        body = {
            "model": autohand.fixture.MODEL,
            "messages": [{"role": "system", "content": "fixture-prompt"}],
            "tools": [{"function": {"name": "tool_search", "parameters": {
                "required": ["query"], "properties": {"query": {"type": "string"}},
            }}}, {"function": {"name": "run_tool_script", "parameters": {
                "required": ["script"], "properties": {"script": {"type": "string"}},
            }}}],
        }
        self.assertNotEqual(probe.response(body)[0]["content"], "fixture-answer")
        self.assertFalse(probe.saw_catalog)
        body["messages"][0]["role"] = "user"
        script = body["tools"].pop()
        self.assertNotEqual(probe.response(body)[0]["content"], "fixture-answer")
        self.assertFalse(probe.saw_catalog)
        body["tools"].append(script)
        delta, finish = probe.response(body)
        self.assertEqual(finish, "tool_calls")
        call = delta["tool_calls"][0]
        self.assertEqual(call["function"]["name"], "tool_search")
        self.assertEqual(json.loads(call["function"]["arguments"]), {"query": "read_file"})
        self.assertTrue(probe.saw_catalog)
        body["messages"].append({"role": "tool", "tool_call_id": "wrong", "content": "read_file"})
        with self.assertRaisesRegex(AssertionError, "missing or ambiguous correlated tool result"):
            probe.response(body)
        self.assertFalse(probe.search_completed)
        body["messages"][-1].update(tool_call_id=call["id"], content=json.dumps([{
            "name": "read_file", "parameters": {
                "required": ["path"], "properties": {"path": {"type": "string"}},
            },
        }]))
        delta, finish = probe.response(body)
        self.assertEqual(finish, "tool_calls")
        call = delta["tool_calls"][0]
        self.assertEqual(call["function"]["name"], "run_tool_script")
        self.assertEqual(json.loads(call["function"]["arguments"]), {
            "script": 'return await tools.read_file({"path": "private.txt"});',
        })
        self.assertTrue(probe.search_completed)
        self.assertFalse(probe.read_completed)
        result = {"ok": True, "result": {"ok": True, "output": "1: private-marker"},
                  "calls": {"total": 1, "failed": 0, "byTool": {"read_file": 1}}}
        body["messages"].append({"role": "tool", "tool_call_id": "wrong-read",
                                 "content": json.dumps(result)})
        with self.assertRaisesRegex(AssertionError, "missing or ambiguous correlated tool result"):
            probe.response(body)
        self.assertFalse(probe.read_completed)
        body["messages"][-1]["tool_call_id"] = call["id"]
        self.assertEqual(probe.response(body), ({"content": "fixture-answer"}, "stop"))
        self.assertTrue(probe.read_completed)

    def test_code_mode_read_rejects_failures_wrong_content_and_extra_dispatch(self):
        valid = {"ok": True, "result": {"ok": True, "output": "private-marker"},
                 "calls": {"total": 1, "failed": 0, "byTool": {"read_file": 1}}}
        for change in (
            {"ok": False},
            {"result": {"ok": False, "output": "private-marker"}},
            {"result": {"ok": True, "output": "wrong-marker"}},
            {"calls": {"total": 2, "failed": 0, "byTool": {"read_file": 1, "shell": 1}}},
            {"calls": {"total": 1, "failed": 1, "byTool": {"read_file": 1}}},
            {"result": "private-marker"},
        ):
            with self.subTest(change=change):
                probe = autohand.CodeModeModel("prompt", "answer", "private.txt", "private-marker")
                probe.read_id = "read-id"
                body = {"model": autohand.fixture.MODEL, "messages": [
                    {"role": "user", "content": "prompt"},
                    {"role": "tool", "tool_call_id": "read-id",
                     "content": json.dumps({**valid, **change})},
                ]}
                with self.assertRaisesRegex(AssertionError, "did not return the private file read"):
                    probe.response(body)
                self.assertFalse(probe.read_completed)

    def test_code_mode_rejects_file_content_leaked_before_dispatch(self):
        probe = autohand.CodeModeModel("prompt", "answer", "private.txt", "private-marker")
        with self.assertRaisesRegex(AssertionError, "content appeared before reading"):
            probe.response({"model": autohand.fixture.MODEL, "messages": [
                {"role": "user", "content": "prompt private-marker"},
            ]})

    def test_code_mode_search_rejects_prose_duplicates_and_unknown_required_arguments(self):
        definition = {"name": "read_file", "parameters": {
            "required": ["path"], "properties": {"path": {"type": "string"}},
        }}
        for catalog in (
            [], [{"name": "description mentioning read_file"}], [definition, definition],
            [{"name": "read_file", "parameters": {
                "required": ["path", "unreviewed"], "properties": {"path": {}, "unreviewed": {}},
            }}],
        ):
            with self.subTest(catalog=catalog):
                probe = autohand.CodeModeModel("prompt", "answer", "private.txt", "private-marker")
                probe.search_id = "search-id"
                with self.assertRaisesRegex(AssertionError, "exact read_file tool|read_file schema"):
                    probe.response({"model": autohand.fixture.MODEL, "messages": [
                        {"role": "user", "content": "prompt"},
                        {"role": "tool", "tool_call_id": "search-id", "content": json.dumps(catalog)},
                    ]})
                self.assertFalse(probe.search_completed)
                self.assertIsNone(probe.read_id)

    def test_code_mode_observation_rejects_a_different_model(self):
        probe = autohand.CodeModeModel("fixture-prompt", "fixture-answer", "private.txt", "private-marker")
        with self.assertRaisesRegex(AssertionError, "unexpected AutoHand fixture model"):
            probe.response({"model": "wrong"})
