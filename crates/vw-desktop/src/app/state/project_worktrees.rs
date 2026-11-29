pub use desktop_settings_workspace::state::*;

pub(crate) fn worktree_identity(app: &crate::app::App) -> WorktreeSettingsIdentity {
    WorktreeSettingsIdentity::from_endpoint(
        &crate::app::gateway_client_endpoint(),
        app.worktree_settings.selected_project.clone(),
    )
}

pub(crate) fn worktree_policy_identity() -> WorktreeSettingsIdentity {
    WorktreeSettingsIdentity::from_endpoint(&crate::app::gateway_client_endpoint(), None)
}
