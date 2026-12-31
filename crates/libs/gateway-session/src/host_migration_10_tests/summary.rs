use super::{refresh_task_session_summaries, task_session_summary_needs_refresh};
use session_info as session;

fn summary(files: i64, additions: i64, deletions: i64) -> session::Summary {
    session::Summary { additions, deletions, files, diffs: None }
}

fn info_with_summary(id: &str, summary: Option<session::Summary>) -> session::Info {
    session::Info {
        id: id.to_string(),
        slug: "fixture-slug".to_string(),
        project_id: "fixture-project".to_string(),
        directory: "/tmp/fixture".to_string(),
        parent_id: None,
        summary,
        share: None,
        title: "Fixture".to_string(),
        version: "test".to_string(),
        time: session::TimeInfo { created: 1, updated: 1, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

#[test]
fn task_session_summary_needs_refresh_only_for_empty_task_board_summaries() {
    let non_task = info_with_summary("ses-fixture", None);
    assert!(!task_session_summary_needs_refresh(&non_task));

    let missing = info_with_summary("task-board-missing", None);
    assert!(task_session_summary_needs_refresh(&missing));

    let zero = info_with_summary("task-board-zero", Some(summary(0, 0, 0)));
    assert!(task_session_summary_needs_refresh(&zero));

    let with_files = info_with_summary("task-board-files", Some(summary(1, 0, 0)));
    assert!(!task_session_summary_needs_refresh(&with_files));

    let with_additions = info_with_summary("task-board-additions", Some(summary(0, 1, 0)));
    assert!(!task_session_summary_needs_refresh(&with_additions));

    let with_deletions = info_with_summary("task-board-deletions", Some(summary(0, 0, 1)));
    assert!(!task_session_summary_needs_refresh(&with_deletions));
}

#[tokio::test]
async fn refresh_task_session_summaries_preserves_summary_when_refresh_fails() {
    let original = summary(0, 0, 0);
    let mut sessions =
        vec![info_with_summary("task-board-missing-refresh-fixture", Some(original.clone()))];

    refresh_task_session_summaries(&mut sessions, async |_| {
        Err("fixture refresh failed".to_string())
    })
    .await;

    let refreshed = sessions[0].summary.as_ref().expect("summary should be preserved");
    assert_eq!(refreshed.files, original.files);
    assert_eq!(refreshed.additions, original.additions);
    assert_eq!(refreshed.deletions, original.deletions);
}

#[tokio::test]
async fn ui_session_list_and_status_push_directory_scope_to_project_lookup() {
    use std::collections::HashMap;
    use std::future::Future;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Json;
    use axum::extract::Query;
    use axum::http::HeaderMap;
    use gateway_instance::host::InstanceQuery;
    use session_port::{CreateSessionInput, LifecycleError, SessionScope, SessionSnapshot};
    use vw_api_transport::TenantScope;

    use crate::session_host::{PreparedTurnFork, SessionHost};
    use crate::session_ops::{ui_session_list, ui_session_status};
    use crate::shared::UiSessionListQuery;

    static LIST_ALL_CALLS: AtomicUsize = AtomicUsize::new(0);
    static LIST_PROJECT_CALLS: AtomicUsize = AtomicUsize::new(0);

    struct DummyFork;
    impl PreparedTurnFork for DummyFork {
        fn source_directory(&self) -> &str {
            "/tmp/scoped"
        }
        async fn persist(self) -> Result<session::Info, session::Error> {
            unreachable!()
        }
    }

    struct ScopedListHost;
    impl crate::message_host::MessageHost for ScopedListHost {
        fn current_tenant_scope() -> TenantScope {
            TenantScope::default()
        }
        fn resolve_directory(_: &InstanceQuery, _: &HeaderMap) -> String {
            "/tmp/scoped".to_string()
        }
        fn with_tenant_instance<T: Send + 'static>(
            _: TenantScope,
            _: String,
            action: impl FnOnce() -> gateway_instance::host::HostFuture<
                Result<T, gateway_types::ApiError>,
            > + Send
            + 'static,
        ) -> gateway_instance::host::HostFuture<Result<T, gateway_types::ApiError>> {
            action()
        }
    }

    impl SessionHost for ScopedListHost {
        type State = ();
        type Fork = DummyFork;
        fn child_followup(_: String) -> session_port::child_agent::ChildAgentFollowup {
            unreachable!()
        }
        async fn with_tenant_scope<T: Send>(
            _: TenantScope,
            future: impl Future<Output = T> + Send,
        ) -> T {
            future.await
        }
        fn status_list() -> HashMap<String, session_port::SessionStatus> {
            HashMap::new()
        }
        fn is_successful_finish_reason(_: Option<&str>) -> bool {
            true
        }
        fn first_response_source(content: &str) -> String {
            content.to_string()
        }
        fn resolve_scope(
            _: &TenantScope,
            directory: Option<&str>,
            _: Option<&str>,
        ) -> Option<String> {
            (directory == Some("/tmp/scoped")).then(|| "proj-scoped".to_string())
        }
        fn has_committed_first_response(_: &TenantScope, _: &str, _: &str) -> anyhow::Result<bool> {
            Ok(false)
        }
        fn deletion_candidates(_: &TenantScope) -> anyhow::Result<Vec<session::Info>> {
            Ok(Vec::new())
        }
        fn ensure_ready(_: &str) -> Result<(), String> {
            Ok(())
        }
        async fn create_session(_: CreateSessionInput) -> Result<SessionSnapshot, LifecycleError> {
            unreachable!()
        }
        async fn reserve_session(_: CreateSessionInput) -> Result<SessionSnapshot, LifecycleError> {
            unreachable!()
        }
        async fn load_session(_: SessionScope, _: &str) -> Result<SessionSnapshot, LifecycleError> {
            unreachable!()
        }
        async fn get(_: &str) -> Result<session::Info, session::Error> {
            unreachable!()
        }
        async fn get_any(_: &str) -> Result<session::Info, session::Error> {
            unreachable!()
        }
        async fn children(_: &str) -> Result<Vec<session::Info>, session::Error> {
            Ok(Vec::new())
        }
        async fn remove(_: &str) -> Result<(), session::Error> {
            Ok(())
        }
        async fn remove_any(_: &str) -> Result<(), session::Error> {
            Ok(())
        }
        async fn list_all() -> Result<Vec<session::Info>, session::Error> {
            LIST_ALL_CALLS.fetch_add(1, Ordering::Relaxed);
            Ok(Vec::new())
        }
        async fn list_for_project(project: String) -> Result<Vec<session::Info>, session::Error> {
            LIST_PROJECT_CALLS.fetch_add(1, Ordering::Relaxed);
            let mut matching = info_with_summary("ses-scoped", None);
            matching.project_id = project.clone();
            matching.directory = "/tmp/scoped".to_string();
            let mut other_dir = info_with_summary("ses-other-dir", None);
            other_dir.project_id = project;
            other_dir.directory = "/tmp/other".to_string();
            Ok(vec![matching, other_dir])
        }
        async fn remove_archived_locked(_: session::Info) -> Result<(), session::Error> {
            Ok(())
        }
        async fn update(
            _: &str,
            _: impl FnOnce(&mut session::Info) + Send,
        ) -> Result<session::Info, session::Error> {
            unreachable!()
        }
        async fn update_any(
            _: &str,
            _: impl FnOnce(&mut session::Info) + Send,
        ) -> Result<session::Info, session::Error> {
            unreachable!()
        }
        async fn move_to_project(
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<session::Info, session::Error> {
            unreachable!()
        }
        async fn fork(_: &str, _: Option<&str>) -> Result<session::Info, session::Error> {
            unreachable!()
        }
        async fn refresh_summary(_: &str) -> Result<session::Summary, String> {
            unreachable!()
        }
        async fn todo_get(_: &str) -> Vec<vw_api_session::session::GatewaySessionTodoItem> {
            Vec::new()
        }
        async fn todo_update(
            _: String,
            _: Vec<vw_api_session::session::GatewaySessionTodoItem>,
        ) -> Result<(), String> {
            Ok(())
        }
        async fn cleanup_after_message(_: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        async fn process_session(
            _: &str,
            _: &str,
            _: bool,
        ) -> Result<session_port::CompactionOutcome, session::Error> {
            unreachable!()
        }
        async fn generate_title(
            _: String,
            _: String,
            _: Option<String>,
            _: Option<String>,
        ) -> Result<String, String> {
            unreachable!()
        }
        async fn resolve_full_access(
            _: &str,
            _: &str,
            _: Option<bool>,
            _: bool,
        ) -> anyhow::Result<bool> {
            Ok(false)
        }
        async fn invalidate_engine(_: &Self::State, _: &str) {}
        async fn fork_engine(_: &Self::State, _: &str, _: &str) -> anyhow::Result<()> {
            Ok(())
        }
        async fn prepare_fork(_: &str, _: &str) -> Result<Self::Fork, session::Error> {
            unreachable!()
        }
        async fn create_checkout(_: Option<&str>) -> Result<worktree_core::Info, String> {
            unreachable!()
        }
        async fn remove_checkout(_: String) -> Result<(), String> {
            Ok(())
        }
        async fn metadata_lock(_: &TenantScope) -> tokio::sync::OwnedMutexGuard<()> {
            unreachable!()
        }
    }

    LIST_ALL_CALLS.store(0, Ordering::Relaxed);
    LIST_PROJECT_CALLS.store(0, Ordering::Relaxed);

    let Json(zero) = ui_session_list::<ScopedListHost>(
        Query(UiSessionListQuery {
            directory: Some("/tmp/scoped".to_string()),
            project_id: None,
            roots: None,
            start: None,
            search: None,
            limit: Some(0),
        }),
        HeaderMap::new(),
    )
    .await
    .expect("zero limit list should succeed without hitting storage");
    assert!(zero.is_empty());
    assert_eq!(LIST_ALL_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(LIST_PROJECT_CALLS.load(Ordering::Relaxed), 0);

    let Json(listed) = ui_session_list::<ScopedListHost>(
        Query(UiSessionListQuery {
            directory: Some("/tmp/scoped".to_string()),
            project_id: None,
            roots: Some(true),
            start: None,
            search: None,
            limit: Some(10),
        }),
        HeaderMap::new(),
    )
    .await
    .expect("directory-scoped list should use project lookup");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "ses-scoped");
    assert_eq!(LIST_ALL_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(LIST_PROJECT_CALLS.load(Ordering::Relaxed), 1);

    let Json(statuses) = ui_session_status::<ScopedListHost>(
        Query(InstanceQuery { directory: Some("/tmp/scoped".to_string()) }),
        HeaderMap::new(),
    )
    .await
    .expect("directory-scoped status should avoid list_all");
    assert!(statuses.contains_key("ses-scoped"));
    assert!(!statuses.contains_key("ses-other-dir"));
    assert_eq!(LIST_ALL_CALLS.load(Ordering::Relaxed), 0);
    assert_eq!(LIST_PROJECT_CALLS.load(Ordering::Relaxed), 2);
}
