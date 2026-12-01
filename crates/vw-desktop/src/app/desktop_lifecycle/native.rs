//! Map native events and inject the desktop configuration directory.
use crate::app::message::GeneralSettingsMessage;
use desktop_platform::native_lifecycle as native;
pub(crate) use native::{ensure_tray, remove_tray, refresh_tray_locale, refresh_tray_state,
    launch_at_login_enabled, read_launch_at_login, set_launch_at_login};
fn preference_path() -> Result<std::path::PathBuf, String> {
    crate::app::project_dirs()
        .map(|dirs| dirs.config_dir().join("desktop-lifecycle.json"))
        .ok_or_else(|| "无法定位本机配置目录".into())
}
pub(crate) fn close_to_tray_enabled() -> bool {
    native::close_to_tray_enabled(preference_path())
}
pub(crate) fn save_close_to_tray(enabled: bool) -> Result<(), String> {
    native::save_close_to_tray(preference_path(), enabled)
}
pub(crate) fn poll_tray() -> Vec<GeneralSettingsMessage> {
    native::poll_tray().into_iter().map(|event| match event {
        native::TrayEvent::Show => GeneralSettingsMessage::TrayShow,
        native::TrayEvent::Quit => GeneralSettingsMessage::TrayQuit,
        native::TrayEvent::NewChat => GeneralSettingsMessage::TrayNewChat,
        native::TrayEvent::Search => GeneralSettingsMessage::TraySearch,
        native::TrayEvent::OpenChat { directory, id } => {
            GeneralSettingsMessage::TrayOpenChat { directory, id }
        }
        native::TrayEvent::CheckUpdate => GeneralSettingsMessage::TrayCheckUpdate,
        native::TrayEvent::OpenApp(app) => GeneralSettingsMessage::TrayOpenApp(app),
        native::TrayEvent::ProviderSwitch(id) => GeneralSettingsMessage::TrayProviderSwitch(id),
    }).collect()
}

pub(crate) fn tray_chat_sessions(app: &crate::app::App) -> impl Iterator<Item = &session_info::Info> {
    app.session_state
        .sessions
        .iter()
        .chain(app.workspace_state.project_sessions.values().flatten())
        .filter(|session| {
            session.is_user_navigable()
                && session.time.archived.is_none()
                && !app.session_state.archived_session_ids.contains(&session.id)
                && !session.directory.trim().is_empty()
                && (session
                    .parent_id
                    .as_deref()
                    .is_none_or(|id| id.trim().is_empty())
                    || session.is_visible_task())
        })
}

pub(crate) fn refresh_tray_chats(app: &crate::app::App) {
    native::refresh_tray_chats(|| tray_chat_snapshot(app));
}

fn tray_chat_snapshot(app: &crate::app::App) -> (Vec<native::TrayChat>, Vec<native::TrayChat>) {
    const MENU_LIMIT: usize = 5;
    const TITLE_LIMIT: usize = 44;

    let mut sessions = tray_chat_sessions(app).collect::<Vec<_>>();
    sessions.sort_unstable_by(|left, right| {
        right
            .time
            .updated
            .cmp(&left.time.updated)
            .then_with(|| left.id.cmp(&right.id))
            .then_with(|| left.directory.cmp(&right.directory))
    });
    let mut seen = std::collections::HashSet::new();
    let pinned_keys: std::collections::HashSet<_> = app
        .session_ui_projection
        .pinned
        .iter()
        .map(|(project, id)| (project.as_str(), id.as_str()))
        .collect();
    let mut pinned = Vec::new();
    let mut recent = Vec::new();
    for session in sessions {
        if !seen.insert(&session.id) {
            continue;
        }
        let rows = if pinned_keys.contains(&(session.project_id.as_str(), session.id.as_str())) {
            &mut pinned
        } else {
            &mut recent
        };
        if rows.len() >= MENU_LIMIT {
            continue;
        }
        let title = crate::app::i18n::other::session_title(app, &session.id, &session.title);
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut chars = title.chars();
        let mut label = chars.by_ref().take(TITLE_LIMIT).collect::<String>();
        if label.is_empty() {
            label = crate::app::i18n::I18n::new(app.general_settings.desktop_locale)
                .__("未命名会话")
                .to_owned();
        }
        if chars.next().is_some() {
            label.push('…');
        }
        rows.push(native::TrayChat {
            directory: session.directory.clone(),
            id: session.id.clone(),
            label,
        });
        if pinned.len() == MENU_LIMIT && recent.len() == MENU_LIMIT {
            break;
        }
    }
    (pinned, recent)
}

pub(crate) fn refresh_tray_providers(app: &crate::app::App) {
    let state = &app.app_providers;
    let (signature, enabled, rows) = desktop_provider_apps::tray_switch::menu(
        state.scope.as_ref(), state.generation, state.snapshot.as_ref(),
        app.shutdown_requested, state.loading, state.tray_switch.is_some(),
    );
    native::refresh_tray_providers(signature, enabled, state.generation, rows);
}
