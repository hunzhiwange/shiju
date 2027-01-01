use crate::app::{App, Message};
use desktop_search::components::search_panel::{self as panel, CachedViewData, ViewData};
pub(crate) use desktop_search::components::search_panel::{input_id, reset_scroll, reveal_result};
use desktop_ui_controls::system_settings_common::settings_inactive_view;
use iced::Element;

fn search_labels(
    i18n: crate::app::i18n::I18n,
    files_only: bool,
) -> [&'static str; 5] {
    [
        if files_only {
            i18n.__("搜索文件")
        } else {
            i18n.__("搜索文件 / 项目 / 历史会话")
        },
        i18n.__("关闭"),
        i18n.__("文件"),
        i18n.__("项目"),
        i18n.__("历史会话"),
    ]
}

fn search_files(app: &App) -> &[String] {
    match app.search.file_target {
        #[cfg(not(target_arch = "wasm32"))]
        Some(desktop_search::FileTarget::Checkout(epoch)) => {
            app.git_workbench.checkout_results(epoch)
        }
        _ => app.cached_search_panel_file_results(),
    }
}

fn link_match(app: &App) -> Option<panel::SessionSearchMatch> {
    if app.search.file_target.is_some() {
        return None;
    }
    let query = app.search.search_text.trim();
    let id = desktop_platform::session_link_id(query)?;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    Some(panel::SessionSearchMatch {
        id: query.to_owned(),
        title: i18n.__("打开链接中的会话").to_owned(),
        preview: Some(id.to_owned()),
        directory: String::new(),
    })
}

pub(crate) fn cached_data(app: &App) -> CachedViewData<'_> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let files_only = app.search.file_target.is_some();
    CachedViewData {
        search_text: &app.search.search_text,
        files: search_files(app),
        projects: if files_only { &[] } else { app.search.cached_projects() },
        sessions: if files_only { &[] } else { app.search.cached_sessions() },
        selected_result: app.search.selected_result,
        labels: search_labels(i18n, files_only),
    }
}

pub(crate) fn data(app: &App) -> ViewData<'_> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let files_only = app.search.file_target.is_some();
    if let Some(link) = link_match(app) {
        return ViewData {
            search_text: &app.search.search_text,
            files: &[],
            projects: Vec::new(),
            sessions: vec![link],
            selected_result: Some(0),
            labels: search_labels(i18n, files_only),
        };
    }
    ViewData {
        search_text: &app.search.search_text,
        files: search_files(app),
        projects: if files_only { Vec::new() } else { app.search.cached_project_refs() },
        sessions: if files_only { Vec::new() } else { app.search.cached_sessions().to_vec() },
        selected_result: app.search.selected_result,
        labels: search_labels(i18n, files_only),
    }
}

pub fn with_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    use iced::widget::stack;
    if app.search.show_search_overlay {
        let modal = if link_match(app).is_some() {
            panel::overlay(data(app)).map(Message::Search)
        } else {
            panel::overlay_cached(cached_data(app)).map(Message::Search)
        };
        stack![settings_inactive_view(base), modal].into()
    } else {
        stack![base].into()
    }
}

#[cfg(test)]
pub(super) fn view(app: &App) -> Element<'_, Message> {
    if link_match(app).is_some() {
        panel::view(data(app)).map(Message::Search)
    } else {
        panel::view_cached(cached_data(app)).map(Message::Search)
    }
}
