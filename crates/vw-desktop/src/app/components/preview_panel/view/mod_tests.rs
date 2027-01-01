use super::view;
use crate::app::components::editor::Editor;
use crate::app::{App, Message, PreviewTab, Screen};
use iced::widget::Id;

fn app() -> App {
    App::new().0
}

fn tab(path: &str, server_key: Option<&'static str>) -> PreviewTab {
    PreviewTab {
        path: path.to_string(),
        standalone_project_root: None,
        title: path.rsplit('/').next().unwrap_or(path).to_string(),
        content: "fn main() {}".to_string(),
        is_dirty: false,
        truncated: false,
        read_only: false,
        auto_save_revision: 0,
        editor: Editor::new("fn main() {}", "rust"),
        scroll_id: Id::unique(),
        #[cfg(not(target_arch = "wasm32"))]
        lsp_server_key: server_key,
        #[cfg(not(target_arch = "wasm32"))]
        lsp_uri: Some(format!("file://{path}")),
        #[cfg(not(target_arch = "wasm32"))]
        lsp_language_id: Some("rust".to_string()),
    }
}

fn keep(element: iced::Element<'_, Message>) {
    std::hint::black_box(element);
}

#[test]
fn project_editor_and_split_files_use_their_own_document() {
    let mut app = app();
    let nav = &mut app.navigation_tabs;
    nav.screen = Screen::Project;
    nav.project_path = Some("/project".into());
    nav.preview_tabs = vec![tab("/project/main.rs", None)];
    nav.active_preview_path = Some("/project/main.rs".into());
    nav.standalone_preview_tabs = vec![tab("/one.rs", None), tab("/two.rs", None)];
    nav.standalone_preview_active_path = Some("/two.rs".into());
    app.main_tabs.editor_selection = Some("/one.rs".into());
    for (pane, expected) in [
        (super::Pane::project(&app), "/project/main.rs"),
        (super::Pane::standalone(&app), "/one.rs"),
        (super::Pane::file(&app, "/two.rs", false), "/two.rs"),
    ] {
        assert_eq!(pane.document().unwrap().path, expected);
        keep(super::render(&app, pane));
    }
}

#[test]
fn view_builds_project_preview_with_tabs_and_content() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.active_preview_path = Some("/tmp/main.rs".to_string());
    app.navigation_tabs.preview_tabs = vec![tab("/tmp/main.rs", None)];

    keep(view(&app));
}

#[test]
fn app_view_builds_preview_settings_overlay_when_enabled() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Preview;
    app.preview_state.show_preview_settings = true;

    keep(app.view());
}

#[test]
fn view_builds_changes_layout_without_preview_header() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.file_manager.file_manager_show_changes = true;

    keep(view(&app));
}

#[test]
fn view_builds_preview_without_an_active_file() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Preview;
    app.navigation_tabs.active_preview_path = None;
    app.file_manager.file_manager_show_changes = false;

    keep(view(&app));
}

#[test]
fn view_builds_breadcrumb_when_active_file_has_no_matching_tab() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/tmp/project".to_string());
    app.navigation_tabs.active_preview_path = Some("/tmp/project/src/missing.rs".to_string());

    keep(view(&app));
}

#[test]
fn view_builds_context_menu_with_and_without_anchor() {
    let mut app = app();
    app.preview_state.show_preview_context_menu = true;

    keep(view(&app));

    app.preview_state.preview_context_menu_pos = Some((18.0, 27.0));
    keep(view(&app));
}

#[test]
fn view_builds_inside_fullscreen_workspace_resources() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.git.git_diff_fullscreen = true;

    keep(view(&app));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_requires_matching_active_tab() {
    let mut app = app();
    assert!(super::active_preview_lsp_badge(&app).is_none());

    app.navigation_tabs.active_preview_path = Some("/tmp/main.rs".to_string());
    assert!(super::active_preview_lsp_badge(&app).is_none());

    app.navigation_tabs.preview_tabs = vec![tab("/tmp/main.rs", Some("rust-analyzer"))];
    assert!(super::active_preview_lsp_badge(&app).is_some());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn active_preview_lsp_badge_builds_working_state_from_progress() {
    let mut app = app();
    app.navigation_tabs.active_preview_path = Some("/tmp/main.rs".to_string());
    app.navigation_tabs.preview_tabs = vec![tab("/tmp/main.rs", Some("rust-analyzer"))];
    app.preview_state.lsp_progress.insert(
        "rust-analyzer".to_string(),
        std::collections::HashMap::from([(
            "index".to_string(),
            crate::app::preview::LspProgress {
                title: "indexing".to_string(),
                message: None,
                percentage: None,
            },
        )]),
    );

    assert!(super::active_preview_lsp_badge(&app).is_some());
}
