"""Offline checks for the siGit Skill build and evidence boundaries."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_sigit_linux_skill_snapshot as probe


def fixture(name):
    return {"name": name, "body": name + "-instruction", "attachment": name + "-attachment"}


class SkillSnapshotTests(unittest.TestCase):
    def test_callback_checks_original_call_and_exact_path_before_returning_fixture(self):
        selected, hidden = fixture("selected"), fixture("hidden")
        turn = probe.SkillTurn(selected, hidden, action="read_file")
        consent = {"id": 1, "method": "session/request_permission", "params": {
            "sessionId": "owned", "toolCall": {"title": "read_file", "toolCallId": turn.call_id,
                                                "rawInput": turn.arguments},
            "options": [{"optionId": "allow_once"}, {"optionId": "reject_once"}],
        }}
        read = {"id": 2, "method": "fs/read_text_file", "params": {
            "sessionId": "owned", "path": turn.path, "_meta": {"shijuCallId": turn.call_id},
        }}
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "attachment.txt"
            file.write_text(selected["attachment"])
            for decision in ("allow_once", "reject_once", "wrong_id", "wrong_path", "revoked", None):
                with self.subTest(decision=decision):
                    host = probe.NativeCallbacks(turn, "owned", decision, {turn.path: file})
                    peer = SimpleNamespace(child=SimpleNamespace(stdin=StringIO()))
                    if decision is None:
                        with self.assertRaisesRegex(AssertionError, "approval frame"):
                            host.callback(peer, consent)
                        host.validate()
                        continue
                    host.callback(peer, consent)
                    if decision == "reject_once":
                        with self.assertRaisesRegex(AssertionError, "callback identity"):
                            host.callback(peer, read)
                    else:
                        params = dict(read["params"], _meta={"shijuCallId": "mismatched-call"})
                        with self.assertRaisesRegex(AssertionError, "callback identity"):
                            host.callback(peer, dict(read, params=params))
                        params = dict(read["params"], path=f"{probe.ROOT}/selected/SKILL.md")
                        with self.assertRaisesRegex(AssertionError, "callback identity"):
                            host.callback(peer, dict(read, params=params))
                        host.callback(peer, read)
                        with self.assertRaisesRegex(AssertionError, "repetition"):
                            host.callback(peer, read)
                    host.validate()
                    reply = json.loads(peer.child.stdin.getvalue().splitlines()[-1])
                    if decision == "allow_once":
                        self.assertEqual(reply["result"]["content"], selected["attachment"])
                    elif decision == "reject_once":
                        self.assertEqual(reply["result"]["outcome"]["optionId"], "reject_once")
                    else:
                        self.assertEqual(reply["error"]["code"], -32602)

    def test_model_requires_only_the_selected_catalog_and_validates_the_tool_result(self):
        selected, hidden = fixture("selected"), fixture("hidden")
        turn = probe.SkillTurn(selected, hidden, action="skill")
        turn.expected = selected["body"]
        payload = {"model": probe.MODEL, "stream": True, "messages": [
            {"role": "user", "content": turn.marker}],
            "tools": [{"function": {"name": "skill", "description": "selected is available"}},
                      {"function": {"name": "read_file"}}],
        }
        first, stop = turn.response(payload)
        self.assertEqual(stop, "tool_calls")
        self.assertEqual(first["tool_calls"][0]["id"], turn.call_id)
        payload["messages"].extend([{"role": "tool", "tool_call_id": "earlier", "content": hidden["body"]},
                                    {"role": "tool", "tool_call_id": turn.call_id, "content": selected["body"]}])
        self.assertEqual(turn.response(payload), ({"content": turn.reply}, "stop"))
        turn = probe.SkillTurn(selected, hidden, action="read_file", marker=turn.marker)
        payload["tools"][0]["function"]["description"] = "selected and hidden"
        with self.assertRaisesRegex(AssertionError, "catalog"):
            turn.response(payload)
        turn = probe.SkillTurn(None, hidden, marker=turn.marker)
        with self.assertRaisesRegex(AssertionError, "without a Skill"):
            turn.response(payload)

    def test_review_requires_two_skill_receipts_for_one_target_and_engine(self):
        source = probe.read_json(probe.sigit.ROOT / probe.SOURCE)["prepared_tree_sha256"]
        with tempfile.TemporaryDirectory() as folder:
            isolate, skill, review = (Path(folder) / name for name in ("isolate", "skill", "review"))
            engine = "1" * 64
            common = {"candidate_only": True, "formal_gateway": False, "architecture": "aarch64",
                      "revision": probe.SKILL_REVISION, "source_tree_sha256": source,
                      "supervisor_sha256": "2" * 64}
            native = dict(common, files={"package/sigit": {"sha256": engine, "executable": True}},
                          processes_reaped=True)
            mounted = dict(common, engine_sha256=engine, observed_cases=probe.COUNTS,
                           mounted_read_only=True, removed_socket_paths=1)
            isolate.write_text(json.dumps(native))
            skill.write_text(json.dumps(mounted))
            approval = {"prepared_tree_sha256": source, "isolation_receipt_sha256": probe.sha256(isolate),
                        "skill_snapshot_isolation_receipt_sha256": probe.sha256(skill),
                        "runtime": probe.runtime_contract(native)}
            envelope = {"experimental_only": True, "reviewed_runtime": approval}
            review.write_text(json.dumps(envelope))
            self.assertEqual(probe.review_inputs(review, isolate, skill), approval)
            for change in ({"engine_sha256": "3" * 64}, {"architecture": "x86_64"},
                           {"revision": "sigit-1.7.10-model-source-v6-unix-mcp"},
                           {"observed_cases": dict(probe.COUNTS, revoked_reads=1)}):
                skill.write_text(json.dumps(dict(mounted, **change)))
                approval["skill_snapshot_isolation_receipt_sha256"] = probe.sha256(skill)
                review.write_text(json.dumps(envelope))
                with self.assertRaisesRegex(AssertionError, "two siGit Skill receipts"):
                    probe.review_inputs(review, isolate, skill)

    def test_review_uses_the_real_skill_receipts_and_rejects_mcp_and_readonly_receipts(self):
        evidence = probe.sigit.ROOT / "docs/dev/acp/mcp-acceptance/linux"
        approved = evidence / "sigit-arm64-v6-skill-experiment.json"
        isolated = evidence / "sigit-arm64-v6-skill-native-isolation.json"
        skill = evidence / "sigit-arm64-v6-skill-native-skill.json"
        contract = probe.review_inputs(approved, isolated, skill)
        self.assertEqual(contract["runtime"]["target"], "aarch64-unknown-linux-gnu")
        self.assertEqual(len(contract["runtime"]["files"]), 8)
        for other in ("sigit-arm64-v6-native-isolation.json", "sigit-arm64-v7-native.json"):
            with self.subTest(other=other), self.assertRaisesRegex(AssertionError, "two siGit Skill receipts"):
                probe.review_inputs(approved, evidence / other, skill)

    def test_prepare_changes_only_the_skill_table_in_an_isolated_archive(self):
        files = (probe.SOURCE, probe.ASSETS / "linux-skill-snapshot.patch", probe.ASSETS / "linux.json",
                 probe.ASSETS / "linux-readonly.json", probe.ASSETS / "linux-unix-mcp-reviewed.json",
                 probe.REVIEW)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            (root / probe.ASSETS).mkdir(parents=True)
            for file in files:
                (root / file).write_bytes((probe.sigit.ROOT / file).read_bytes())
            target = "aarch64-unknown-linux-gnu"
            approval = {"runtime": {"target": target}}
            patch = root / (probe.ASSETS / "linux-skill-snapshot.patch")
            patch.write_bytes(b"edited")
            with self.assertRaisesRegex(AssertionError, "unmodified siGit"):
                probe.prepare(root, approval)
            patch.write_bytes((probe.sigit.ROOT / files[1]).read_bytes())
            for name in ("linux-readonly.json", "linux-unix-mcp-reviewed.json"):
                peer = root / probe.ASSETS / name
                original = peer.read_bytes()
                modified = json.loads(original)
                modified["reviewed_runtimes"] = {target: {"runtime": {}}}
                peer.write_text(json.dumps(modified))
                with self.assertRaisesRegex(AssertionError, "unmodified siGit"):
                    probe.prepare(root, approval)
                peer.write_bytes(original)
            with redirect_stdout(StringIO()):
                probe.prepare(root, approval)
            self.assertEqual(probe.read_json(root / probe.REVIEW), {"reviewed_runtimes": {target: approval}})
            for file in files[:-1]:
                self.assertEqual((root / file).read_bytes(), (probe.sigit.ROOT / file).read_bytes())
            with self.assertRaisesRegex(AssertionError, "unmodified siGit"):
                probe.prepare(root, approval)

    def test_permission_scope_rejects_wrong_ids_foreign_replies_and_persistent_approval(self):
        skill = probe.SkillTurn(fixture("chosen"), fixture("hidden"), action="read_file")
        row = {"id": "pending-approval", "session_id": "own-session",
               "metadata": {"requested_channel": "desktop-acp", "title": skill.action,
                            "arguments": skill.arguments},
               "tool": {"call_id": "gateway-ui-call"}}
        own_query, foreign_query = "?directory=own", "?directory=other"
        with (patch.object(probe, "get", side_effect=[[], [row]]),
              patch.object(probe, "expect_reply_error") as reject):
            probe.check_permission_scope("http://gateway", own_query, "own-session", row, skill,
                                         (foreign_query, "other-session"))
        self.assertEqual(reject.call_args_list, [
            call("http://gateway", f"/permission/{skill.call_id}/reply" + own_query, "once", 404),
            call("http://gateway", "/permission/pending-approval/reply" + foreign_query, "once", 404),
            call("http://gateway", "/permission/pending-approval/reply" + own_query, "always", 400),
        ])
        with patch.object(probe, "expect_reply_error") as reject:
            with self.assertRaisesRegex(AssertionError, "path or name"):
                probe.check_permission_scope("http://gateway", own_query, "own-session",
                                             dict(row, metadata=dict(row["metadata"], arguments={})), skill,
                                             (foreign_query, "other-session"))
            reject.assert_not_called()

    def test_link_rejection_requires_an_admission_error_and_restores_the_regular_attachment(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            chosen = probe.make_skill(root, "chosen")
            hidden = probe.make_skill(root, "hidden")
            file = chosen["path"] / "references/value.txt"
            model = SimpleNamespace(requests={"get": 0, "post": 0})

            def request(*args, **kwargs):
                self.assertTrue(file.is_symlink())
                self.assertEqual(file.resolve(), hidden["path"] / "references/value.txt")
                return 'data: {"type":"chat.error","error":"acp: symbolic links inside skill sources are unsupported"}\n'

            with patch.object(probe, "request", side_effect=request), patch.object(probe, "get", return_value=[]):
                probe.expect_link_rejection("http://gateway", "?directory=own", "draft",
                                            model, chosen, hidden, root)
            self.assertFalse(file.is_symlink())
            self.assertEqual(file.read_text(), chosen["attachment"])
            with patch.object(probe, "request", return_value='data: {"type":"chat.error","error":"unrelated"}\n'):
                with self.assertRaisesRegex(AssertionError, "linked Skill source"):
                    probe.expect_link_rejection("http://gateway", "?directory=own", "draft",
                                                model, chosen, hidden, root)
            self.assertFalse(file.is_symlink())
            self.assertEqual(file.read_text(), chosen["attachment"])

    def test_revoked_turn_requires_cancellation_for_the_original_failed_call_and_no_contents(self):
        turn = probe.SkillTurn(fixture("chosen"), fixture("hidden"), action="read_file")
        turn.selected["pending"] = "never-read-attachment"
        turn.requests = 1
        events = [
            {"type": "chat.tool", "kind": "complete", "call_id": turn.call_id, "status": "failed"},
            {"type": "chat.step_finish", "finish_reason": "cancelled"},
            {"type": "chat.done"},
        ]
        history = {"attachment": "approved-call"}
        replay = {"type": "chat.tool", "kind": "start", "call_id": "approved-call",
                  "content": turn.selected["attachment"]}
        self.assertEqual(probe.verify_formal_turn_result(turn, [replay, *events], historical_reads=history), 1)
        for wrong in (
            [dict(events[0], call_id="different-call"), *events[1:]],
            [events[0], dict(events[1], finish_reason="stop"), events[2]],
            [{"type": "chat.delta", "delta": turn.selected["attachment"]}, *events],
            [dict(replay, content=turn.selected["pending"]), *events],
            [dict(replay, call_id=turn.call_id), *events],
        ):
            with self.assertRaisesRegex(AssertionError, "without reading"):
                probe.verify_formal_turn_result(turn, wrong, historical_reads=history)
        turn.requests = 2
        with self.assertRaisesRegex(AssertionError, "model continuation"):
            probe.verify_formal_turn_result(turn, events, historical_reads=history)


if __name__ == "__main__":
    unittest.main()
