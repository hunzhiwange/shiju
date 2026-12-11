//! 搜索领域与桌面数据、翻译及全局消息的适配。
use crate::app::{App, Message};
use desktop_search::components::search_panel::{self as panel, ViewData};
pub(crate) use desktop_search::components::search_panel::{input_id, reset_scroll, reveal_result};
use desktop_ui_controls::system_settings_common::settings_inactive_view;
use iced::Element;

pub(crate) fn data(app: &App) -> ViewData<'_> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let query = &app.search.search_text;
    let files_only = app.search.file_target.is_some();
    let files = match app.search.file_target {
        #[cfg(not(target_arch = "wasm32"))]
        Some(desktop_search::FileTarget::Checkout(epoch)) => {
            app.git_workbench.checkout_results(epoch)
        }
        _ => app.cached_search_panel_file_results(),
    };
    let (projects, sessions) = if files_only {
        (Vec::new(), Vec::new())
    } else {
        (
            panel::matching_projects(&app.workspace_state.recent_projects, query),
            panel::matching_sessions(
                &app.session_state.sessions,
                &app.session_state.session_previews,
                |session| crate::app::i18n::other::session_title(app, &session.id, &session.title),
                query,
            ),
        )
    };
    ViewData {
        search_text: query,
        files,
        projects,
        sessions,
        selected_result: app.search.selected_result,
        labels: [
            if files_only {
                i18n.__("搜索文件")
            } else {
                i18n.__("搜索文件 / 项目 / 历史会话")
            },
            i18n.__("关闭"),
            i18n.__("文件"),
            i18n.__("项目"),
            i18n.__("历史会话"),
        ],
    }
}

pub fn with_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    use iced::widget::stack;
    if app.search.show_search_overlay {
        let modal = panel::overlay(data(app)).map(Message::Search);
        stack![settings_inactive_view(base), modal].into()
    } else {
        stack![base].into()
    }
}

#[cfg(test)]
pub(super) fn view(app: &App) -> Element<'_, Message> {
    panel::view(data(app)).map(Message::Search)
}
