use super::*;
use crate::message;
use agent_project::instance;
use serde_json::json;
use std::{fs, path::PathBuf};

fn user_message_with_summary(
    id: &str,
    diffs: Vec<snapshot::FileDiff>,
    parts: Vec<message::Part>,
) -> message::WithParts {
    message::WithParts {
        info: message::Info::User(Box::new(message::UserInfo {
            id: id.to_string(),
            session_id: "ses_1".to_string(),
            time: message::UserTime { created: 1 },
            summary: Some(message::FileDiffSummary { title: None, body: None, diffs }),
            agent: "gateway".to_string(),
            model: message::ModelRef { provider_id: String::new(), model_id: String::new() },
            system: None,
            tools: None,
            variant: None,
        })),
        parts,
    }
}

fn modified_file_diff(file: &str, additions: i64, deletions: i64) -> snapshot::FileDiff {
    snapshot::FileDiff {
        file: file.to_string(),
        before: String::new(),
        after: String::new(),
        additions,
        deletions,
        status: Some(snapshot::DiffStatus::Modified),
    }
}

fn part_base(id: &str, message_id: &str) -> message::PartBase {
    message::PartBase {
        id: id.to_string(),
        session_id: "ses_1".to_string(),
        message_id: message_id.to_string(),
    }
}

fn token_info() -> message::TokenInfo {
    message::TokenInfo {
        total: None,
        input: 0,
        output: 0,
        reasoning: 0,
        cache: message::TokenCacheInfo { read: 0, write: 0 },
    }
}

fn assistant_message(id: &str, parent_id: &str) -> message::WithParts {
    message::WithParts {
        info: message::Info::Assistant(Box::new(message::AssistantInfo {
            id: id.to_string(),
            session_id: "ses_1".to_string(),
            time: message::AssistantTime {
                created: 1,
                completed: None,
                processing_elapsed_ms: None,
                llm_elapsed_ms: None,
            },
            error: None,
            parent_id: parent_id.to_string(),
            model_id: String::new(),
            provider_id: String::new(),
            mode: "primary".to_string(),
            agent: "gateway".to_string(),
            path: message::PathInfo { cwd: String::new(), root: String::new() },
            summary: None,
            cost: 0.0,
            tokens: token_info(),
            variant: None,
            finish: None,
        })),
        parts: Vec::new(),
    }
}

#[test]
fn inputs_use_gateway_field_names() {
    let summarize = serde_json::to_value(SummarizeInput {
        session_id: "s1".to_string(),
        message_id: "m1".to_string(),
    })
    .unwrap();
    assert_eq!(summarize["sessionID"], "s1");
    assert_eq!(summarize["messageID"], "m1");

    let diff =
        serde_json::to_value(DiffInput { session_id: "s1".to_string(), message_id: None }).unwrap();
    assert_eq!(diff["sessionID"], "s1");
    assert!(diff.get("messageID").is_none());
}

#[test]
fn inputs_deserialize_gateway_field_names_and_optional_message_id() {
    let summarize: SummarizeInput =
        serde_json::from_value(json!({ "sessionID": "s1", "messageID": "m1" })).unwrap();
    assert_eq!(summarize.session_id, "s1");
    assert_eq!(summarize.message_id, "m1");

    let diff: DiffInput =
        serde_json::from_value(json!({ "sessionID": "s1", "messageID": "m2" })).unwrap();
    assert_eq!(diff.session_id, "s1");
    assert_eq!(diff.message_id.as_deref(), Some("m2"));
}

#[test]
fn error_conversions_preserve_categories_and_display_messages() {
    let session: Error = crate::session_lifecycle::Error::NoProjectContext.into();
    let snapshot: Error = snapshot::Error::Git("invalid snapshot".to_string()).into();
    let llm: Error = llm_runtime::Error::ProviderNotFound("missing-provider".to_string()).into();
    let storage: Error = agent_storage::Error::NotFound(agent_storage::NotFoundError {
        message: "missing record".to_string(),
    })
    .into();

    assert!(matches!(&session, Error::Session(_)));
    assert!(matches!(&snapshot, Error::Snapshot(_)));
    assert!(matches!(&llm, Error::Llm(_)));
    assert!(matches!(&storage, Error::Session(crate::session_lifecycle::Error::Storage(_))));
    assert_eq!(session.to_string(), "no active project context");
    assert_eq!(snapshot.to_string(), "invalid snapshot");
    assert_eq!(llm.to_string(), "provider not found: missing-provider");
    assert_eq!(storage.to_string(), "missing record");
}

#[test]
fn extra_builds_json_map_from_pairs() {
    let map = extra([("title", Value::String("Hello".to_string())), ("count", Value::from(2))]);

    assert_eq!(map.get("title").and_then(Value::as_str), Some("Hello"));
    assert_eq!(map.get("count").and_then(Value::as_i64), Some(2));
}

#[test]
fn extra_handles_empty_input_and_last_duplicate_value_wins() {
    let empty = extra::<0>([]);
    let duplicate = extra([("key", Value::from(1)), ("key", Value::from(2))]);

    assert!(empty.is_empty());
    assert_eq!(duplicate.len(), 1);
    assert_eq!(duplicate.get("key").and_then(Value::as_i64), Some(2));
}

#[test]
fn scoped_session_diff_rejects_legacy_patch_and_summary_fallbacks() {
    let messages = vec![user_message_with_summary(
        "msg_1",
        vec![modified_file_diff("src/main.rs", 2, 1)],
        vec![message::Part::Patch(message::PatchPart {
            base: message::PartBase {
                id: "prt_1".to_string(),
                session_id: "ses_1".to_string(),
                message_id: "msg_1".to_string(),
            },
            hash: "tree_1".to_string(),
            files: vec!["src/main.rs".to_string(), "src/extra.rs".to_string()],
            additions: None,
            deletions: None,
        })],
    )];

    let diffs = compute_diff(&messages).expect("diffs");

    assert!(diffs.is_empty());
}

#[test]
fn compute_diff_empty_messages_returns_no_diffs() {
    let diffs = compute_diff(&[]).expect("diffs");

    assert!(diffs.is_empty());
}

#[test]
fn scoped_session_diff_never_combines_unrelated_turns_or_incomplete_snapshots() {
    let start_only = user_message_with_summary(
        "msg_1",
        vec![modified_file_diff("start.rs", 1, 0)],
        vec![message::Part::StepStart(message::StepStartPart {
            base: part_base("prt_1", "msg_1"),
            snapshot: Some("snapshot-start".to_string()),
        })],
    );
    let finish_only = user_message_with_summary(
        "msg_2",
        vec![modified_file_diff("finish.rs", 0, 1)],
        vec![message::Part::StepFinish(message::StepFinishPart {
            base: part_base("prt_2", "msg_2"),
            reason: "stop".to_string(),
            snapshot: Some("snapshot-finish".to_string()),
            cost: 0.0,
            tokens: token_info(),
        })],
    );

    assert!(compute_diff(std::slice::from_ref(&start_only)).unwrap().is_empty());
    assert!(compute_diff(std::slice::from_ref(&finish_only)).unwrap().is_empty());
    assert!(compute_diff(&[start_only, finish_only]).is_err());
}

#[tokio::test]
async fn summarize_message_returns_ok_for_missing_message_without_side_effects() {
    summarize_message("session-missing", "message-missing", &[]).await.unwrap();
}

#[tokio::test]
async fn summarize_message_returns_ok_for_assistant_target_without_side_effects() {
    let assistant = assistant_message("msg_2", "msg_1");

    summarize_message("ses_1", "msg_2", &[assistant]).await.unwrap();
}

#[tokio::test]
async fn diff_missing_storage_returns_empty_list() {
    let diffs = diff(DiffInput {
        session_id: format!("missing-summary-diff-{}", std::process::id()),
        message_id: Some("msg".to_string()),
    })
    .await;

    assert!(diffs.is_empty());
}

fn isolated_storage(test: &str) -> bool {
    const CHILD: &str = "SHIJU_SCOPED_DIFF_TEST";
    if std::env::var(CHILD).as_deref() == Ok(test) {
        return false;
    }
    let root = tempfile::tempdir().unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg(format!("{}::{test}", module_path!().split_once("::").unwrap().1))
        .args(["--exact", "--test-threads=1"])
        .env(CHILD, test)
        .env("VIBEWINDOW_TEST_HOME", root.path())
        .env("VIBEWINDOW_TEST_ROOT", root.path())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(root.path().join("verified").exists());
    true
}

fn mark_verified() {
    let root = PathBuf::from(std::env::var_os("VIBEWINDOW_TEST_ROOT").unwrap());
    fs::write(root.join("verified"), []).unwrap();
}

#[tokio::test]
async fn scoped_session_diff_ignores_unowned_workspace_changes() {
    if isolated_storage("scoped_session_diff_ignores_unowned_workspace_changes") {
        return;
    }
    use agent_snapshot as snapshot;

    let _env_guard = {
        let previous = std::env::var_os("VIBEWINDOW_TEST_PREFER_SYSTEM_GIT");
        unsafe { std::env::set_var("VIBEWINDOW_TEST_PREFER_SYSTEM_GIT", "1") };
        struct Guard(Option<std::ffi::OsString>);
        impl Drop for Guard {
            fn drop(&mut self) {
                unsafe {
                    match &self.0 {
                        Some(v) => std::env::set_var("VIBEWINDOW_TEST_PREFER_SYSTEM_GIT", v),
                        None => std::env::remove_var("VIBEWINDOW_TEST_PREFER_SYSTEM_GIT"),
                    }
                }
            }
        }
        Guard(previous)
    };

    let dir = tempfile::tempdir().expect("temp dir");
    let worktree = dir.path();

    shell_command::git_std_command()
        .current_dir(worktree)
        .args(["init"])
        .output()
        .expect("git init");
    shell_command::git_std_command()
        .current_dir(worktree)
        .args(["config", "user.name", "Test"])
        .output()
        .expect("git config name");
    shell_command::git_std_command()
        .current_dir(worktree)
        .args(["config", "user.email", "test@example.com"])
        .output()
        .expect("git config email");
    fs::write(worktree.join("initial.txt"), "initial\n").expect("write initial");
    shell_command::git_std_command()
        .current_dir(worktree)
        .args(["add", "."])
        .output()
        .expect("git add");
    shell_command::git_std_command()
        .current_dir(worktree)
        .args(["commit", "-m", "init"])
        .output()
        .expect("git commit");

    let baseline = snapshot::track(worktree).expect("track").expect("baseline hash");

    fs::write(worktree.join("untracked.txt"), "new content\n").expect("write untracked");

    let after = snapshot::track(worktree).expect("track").expect("after hash");

    let session_id = format!("diff-fallback-{}", uuid::Uuid::new_v4());
    let message_id = format!("msg_{}", uuid::Uuid::new_v4());

    instance::provide(worktree, None, move || {
        Box::pin(async move {
            let user_msg = message::WithParts {
                info: message::Info::User(Box::new(message::UserInfo {
                    id: message_id.clone(),
                    session_id: session_id.clone(),
                    time: message::UserTime { created: 1 },
                    summary: None,
                    agent: "gateway".to_string(),
                    model: message::ModelRef {
                        provider_id: String::new(),
                        model_id: String::new(),
                    },
                    system: None,
                    tools: None,
                    variant: None,
                })),
                parts: vec![
                    message::Part::StepStart(message::StepStartPart {
                        base: message::PartBase {
                            id: "part_start".to_string(),
                            session_id: session_id.clone(),
                            message_id: message_id.clone(),
                        },
                        snapshot: Some(baseline),
                    }),
                    message::Part::StepFinish(message::StepFinishPart {
                        base: message::PartBase {
                            id: "part_finish".to_string(),
                            session_id: session_id.clone(),
                            message_id: message_id.clone(),
                        },
                        reason: "stop".to_string(),
                        snapshot: Some(after),
                        cost: 0.0,
                        tokens: message::TokenInfo {
                            total: None,
                            input: 0,
                            output: 0,
                            reasoning: 0,
                            cache: message::TokenCacheInfo { read: 0, write: 0 },
                        },
                    }),
                ],
            };

            message::update_message(&user_msg.info).await.expect("persist message");
            for part in &user_msg.parts {
                message::update_part(part).await.expect("persist part");
            }

            let diffs = diff(DiffInput { session_id: session_id.clone(), message_id: None }).await;

            assert!(diffs.is_empty());

            for part in &user_msg.parts {
                message::remove_part(&session_id, &message_id, part.id())
                    .await
                    .expect("remove test part");
            }
            message::remove_message(&session_id, &message_id).await.expect("remove test message");
        })
    })
    .await
    .expect("instance provide");
    mark_verified();
}

#[tokio::test]
async fn scoped_session_diff_preserves_turns_after_net_empty_and_ignores_old_cache() {
    if isolated_storage("scoped_session_diff_preserves_turns_after_net_empty_and_ignores_old_cache")
    {
        return;
    }
    use crate::turn_history::{bind_turn, collect, remove_history};
    use tool_types::{FileDeltaScope, FileState, record_committed_file_delta};
    use vw_api_session::SessionChangeCoverage;

    let tmp = tempfile::tempdir().unwrap();
    instance::provide(tmp.path(), None, move || {
        Box::pin(async move {
            let session = format!("ses_{}", uuid::Uuid::new_v4());
            let tenant = session_store::ui_store::current_tenant_scope();
            let project = crate::session_lifecycle::project_id().unwrap();
            let dir = instance::directory();
            let path = PathBuf::from(&dir).join("note");
            fs::write(&path, "one\n").unwrap();
            let query = |id: Option<&str>| DiffInput {
                session_id: session.clone(),
                message_id: id.map(str::to_owned),
            };
            storage::write(&["session_diff", &session], &vec![modified_file_diff("old", 8, 4)])
                .await
                .unwrap();
            assert!(diff(query(None)).await.is_empty());
            assert_eq!(
                changes(query(None)).await.unwrap().details().coverage,
                SessionChangeCoverage::Unavailable
            );
            for (user, assistant, before, after) in
                [("u1", "a1", "one\n", "two\n"), ("u2", "a2", "two\n", "one\n")]
            {
                let mut msg = user_message_with_summary(user, vec![], vec![]).info;
                msg.set_session_id(&session);
                message::update_message(&msg).await.unwrap();
                let mut reply = assistant_message(assistant, user).info;
                reply.set_session_id(&session);
                message::update_message(&reply).await.unwrap();
                let binding = bind_turn(&tenant, &project, &dir, &session, user, assistant);
                assert_eq!(binding.committed_revision(), None);
                let batch = collect(&tenant, &project, &dir, &session, assistant).unwrap();
                let scope =
                    FileDeltaScope::new(&PathBuf::from(&dir), assistant, move |d| batch.record(d));
                scope.sync_scope(|| {
                    fs::write(&path, after).unwrap();
                    record_committed_file_delta(
                        &path,
                        FileState::Text(before.into()),
                        None,
                        FileState::Text(after.into()),
                    );
                });
                assert!(binding.committed_revision().is_some());
                let current = changes(query(Some(assistant))).await.unwrap().details();
                assert_eq!(Some(current.revision), binding.committed_revision());
                assert_eq!(current.files.len(), 1);
            }
            let original = message::get(&session, "u1").await.unwrap();
            summarize_message(&session, "u1", &[original]).await.unwrap();
            let message::Info::User(user) = message::get(&session, "u1").await.unwrap().info else {
                panic!("expected user message");
            };
            let summary = user.summary.unwrap();
            assert_eq!(summary.diffs[0].additions, 1);
            assert!(summary.diffs[0].before.is_empty() && summary.diffs[0].after.is_empty());
            let first = diff(query(Some("a1"))).await;
            let mut detail = changes(query(Some("u1"))).await.unwrap().details();
            let stats = totals(&detail).unwrap();
            assert_eq!((stats.files, stats.additions, stats.deletions), (1, 1, 1));
            detail.files[0].file.counts = None;
            assert!(totals(&detail).is_none());
            assert_eq!(first[0].before, "one\n");
            assert_eq!(first[0].after, "two\n");
            assert_eq!(diff(query(Some("u2"))).await[0].after, "one\n");
            assert!(changes(query(Some("wrong"))).await.is_err());
            let net = changes(query(None)).await.unwrap().details();
            assert_eq!(net.coverage, SessionChangeCoverage::Complete);
            assert_eq!(net.revision, 2);
            assert!(net.files.is_empty());
            assert_eq!(totals(&net).unwrap().files, 0);
            assert!(diff(query(None)).await.is_empty());
            let _binding = bind_turn(&tenant, &project, &dir, &session, "live", "pending");
            _binding.incomplete();
            let live = changes(query(Some("pending"))).await.unwrap().details();
            assert_eq!(live.coverage, SessionChangeCoverage::Partial);
            assert!(live.files.is_empty());
            assert!(totals(&live).is_none());
            remove_history(&tenant, &project, &dir, &session).unwrap();
            for id in ["a1", "a2", "u1", "u2"] {
                message::remove_message(&session, id).await.unwrap();
            }
            storage::remove(&["session_diff", &session]).await.unwrap();
        })
    })
    .await
    .unwrap();
    mark_verified();
}
