use super::{Fixture, identity};
use crate::messages::CleanupMessage;
fn update(
    app: &mut Fixture,
    event: CleanupMessage,
) -> iced::Task<crate::messages::WorktreeSettingsMessage> {
    let current = identity(app);
    crate::cleanup::update(
        &mut app.worktree_settings,
        event,
        current,
        0,
        Err("fixture unavailable".into()),
        &mut app.effects,
    )
}

use crate::state::ProjectWorktreeInventory;
use vw_api_worktree::*;
fn app() -> Fixture {
    let mut app = Fixture { project_path: Some("/project".into()), ..Default::default() };
    let identity = identity(&app);
    let state = &mut app.worktree_settings;
    state.managed.inventory = Some(ProjectWorktreeInventory {
        project: serde_json::from_value(serde_json::json!({
            "id": "project", "name": "项目", "directory": "/project", "display_path": "/project",
            "status": "ready", "created_at_ms": 1, "updated_at_ms": 2,
            "git": {"is_repo": true, "has_uncommitted_changes": false}
        }))
        .unwrap(),
        items: Vec::new(),
        git_items: Vec::new(),
        error: None,
    });
    state.managed.identity = Some(identity.clone());
    state.cleanup.identity = Some(identity);
    state.managed.preflight_target = Some(("project".into(), "tree".into()));
    state.managed.preflight = Some(WorktreeDeletionPreflight {
        fingerprint: "current-fingerprint".into(),
        expires_at_ms: u64::MAX,
        confirmation_required: true,
        has_changes: true,
        has_ignored_files: false,
        protection_reasons: vec![],
    });
    app
}

#[test]
fn worktree_cleanup_flow_cross_project_response_is_ignored() {
    let mut app = app();
    let identity = identity(&app);
    app.worktree_settings.cleanup.loading = true;
    app.project_path = Some("/different-project".into());
    let _ = update(
        &mut app,
        CleanupMessage::Loaded { identity, generation: 0, result: Err("old failure".into()) },
    );
    assert!(app.worktree_settings.cleanup.error.is_none());
    assert!(app.worktree_settings.cleanup.project.is_none());
}
#[test]
fn worktree_cleanup_flow_old_epoch_response_is_ignored() {
    let mut app = app();
    let identity = identity(&app);
    crate::cleanup::invalidate(&mut app.worktree_settings);
    app.worktree_settings.cleanup.identity = Some(identity.clone());
    app.worktree_settings.cleanup.loading = true;
    let _ = update(
        &mut app,
        CleanupMessage::Loaded { identity, generation: 0, result: Err("stale".into()) },
    );
    assert!(app.worktree_settings.cleanup.project.is_none());
}
#[test]
fn worktree_cleanup_flow_item_failure_requires_new_preflight() {
    let mut app = app();
    let identity = identity(&app);
    let _ = update(&mut app, CleanupMessage::Confirm);
    let _ = update(
        &mut app,
        CleanupMessage::Deleted {
            identity,
            generation: 1,
            target: ("project".into(), "tree".into()),
            result: Err("protection changed".into()),
        },
    );
    assert!(app.worktree_settings.managed.preflight.is_none());
    assert!(app.worktree_settings.cleanup.pending.is_none());
    assert_eq!(app.worktree_settings.cleanup.outcomes.len(), 1);
    assert!(app.worktree_settings.cleanup.outcomes[0].2.is_err());
    assert_eq!(update(&mut app, CleanupMessage::Confirm).units(), 0);
}
#[test]
fn worktree_cleanup_flow_delete_success_refreshes_and_records_outcome() {
    let mut app = app();
    let identity = identity(&app);
    let _ = update(&mut app, CleanupMessage::Confirm);
    let _ = update(
        &mut app,
        CleanupMessage::Deleted {
            identity,
            generation: 1,
            target: ("project".into(), "tree".into()),
            result: Ok(()),
        },
    );
    assert!(app.worktree_settings.managed.loading);
    assert!(app.worktree_settings.cleanup.loading);
    assert!(app.worktree_settings.cleanup.outcomes[0].2.is_ok());
}
#[test]
fn worktree_cleanup_flow_load_failure_does_not_report_empty_success() {
    let mut app = app();
    let identity = identity(&app);
    app.worktree_settings.cleanup.loading = true;
    let _ = update(
        &mut app,
        CleanupMessage::Loaded { identity, generation: 0, result: Err("offline".into()) },
    );
    assert!(app.worktree_settings.cleanup.project.is_none());
    assert_eq!(app.worktree_settings.cleanup.error.as_deref(), Some("offline"));
}
#[test]
fn worktree_cleanup_flow_cancel_rejects_late_preflight() {
    let mut app = app();
    let identity = identity(&app);
    let preflight = app.worktree_settings.managed.preflight.clone().unwrap();
    let _ = update(&mut app, CleanupMessage::Cancel);
    let _ = super::update_worktrees(
        &mut app,
        crate::messages::WorktreeSettingsMessage::Managed(
            crate::messages::ManagedMessage::PreflightLoaded {
                identity,
                generation: 0,
                target: ("project".into(), "tree".into()),
                result: Ok(preflight),
            },
        ),
    );
    assert!(app.worktree_settings.managed.preflight.is_none());
    assert!(app.worktree_settings.managed.preflight_target.is_none());
    assert_eq!(update(&mut app, CleanupMessage::Confirm).units(), 0);
}
#[test]
fn worktree_cleanup_flow_preflight_cannot_cross_project() {
    let mut app = app();
    let identity = identity(&app);
    let preflight = app.worktree_settings.managed.preflight.take().unwrap();
    app.project_path = Some("/other".into());
    let _ = super::update_worktrees(
        &mut app,
        crate::messages::WorktreeSettingsMessage::Managed(
            crate::messages::ManagedMessage::PreflightLoaded {
                identity,
                generation: 0,
                target: ("project".into(), "tree".into()),
                result: Ok(preflight),
            },
        ),
    );
    assert!(app.worktree_settings.managed.preflight.is_none());
    assert_eq!(update(&mut app, CleanupMessage::Confirm).units(), 0);
}
#[test]
fn worktree_cleanup_flow_delete_revokes_inflight_cleanup_suggestions() {
    let mut app = app();
    let identity = identity(&app);
    app.worktree_settings.cleanup.loading = true;
    let _ = update(&mut app, CleanupMessage::Confirm);
    assert!(!app.worktree_settings.cleanup.loading);
    let _ = update(
        &mut app,
        CleanupMessage::Loaded { identity, generation: 0, result: Err("stale".into()) },
    );
    assert!(app.worktree_settings.cleanup.project.is_none());
    assert!(app.worktree_settings.cleanup.pending.is_some());
}
