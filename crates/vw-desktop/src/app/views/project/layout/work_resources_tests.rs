use iced::advanced::renderer::Headless;
use iced::advanced::{Layout, layout, mouse, renderer, widget::Tree};
use iced::{Font, Pixels, Rectangle, Size, Theme};

use crate::app::state::{WorkResourceMode, WorkspaceMode};
use crate::app::{App, Screen};

use super::work_resources::{self, ResourceBodyKind};

const VIEWPORT: Size = Size::new(760.0, 720.0);

fn code_panel_snapshot(app: &App) -> (bool, bool, f32, bool, bool, bool) {
    (
        app.navigation_panels.show_diff,
        app.file_manager.show_file_manager,
        app.layout_drag.split_ratio,
        app.chat_interaction.chat_panel_fullscreen,
        app.git.git_diff_fullscreen,
        app.preview_state.show_preview_fullscreen_overlay,
    )
}

#[test]
fn work_resource_panel_routes_overview_workspace_files_and_browser() {
    let project = tempfile::tempdir().expect("temporary project should be created");
    std::fs::create_dir(project.path().join("src")).expect("minimal source directory");

    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(project.path().to_string_lossy().into_owned());
    app.git.git_changed_files = vec!["src/lib.rs".into(), "README.md".into()];

    for (mode, expected) in [
        (WorkResourceMode::Overview, ResourceBodyKind::Overview),
        (WorkResourceMode::Subagents, ResourceBodyKind::Overview),
        (WorkResourceMode::WorkspaceFiles, ResourceBodyKind::WorkspaceFiles),
        #[cfg(not(target_arch = "wasm32"))]
        (WorkResourceMode::Browser, ResourceBodyKind::Browser),
    ] {
        app.navigation_workspace.work_resource_mode = mode;
        assert_eq!(work_resources::body_kind(mode, false), expected);
        let _ = work_resources::view(&app, WorkspaceMode::Work, false);
    }
    assert_eq!(
        work_resources::body_kind(WorkResourceMode::Subagents, true),
        ResourceBodyKind::Subagents,
    );

    let overview = work_resources::overview_model(&app);
    assert_eq!(overview.project_path, project.path().to_string_lossy());
    assert_eq!(overview.changed_files, 2);
    assert!(!overview.is_git_repo);

    let _repo = git2::Repository::init(project.path()).expect("init repository");
    // Only a Git refresh observes external changes. Drawing the overview is read-free.
    assert!(!work_resources::overview_model(&app).is_git_repo);
    app.git.git_changed_files_repo_path =
        crate::app::components::git_panel::git_repo_path_for_app(&app);
    assert!(work_resources::overview_model(&app).is_git_repo);
}

#[test]
fn work_resource_files_reuse_existing_file_manager_without_mutating_code_flags() {
    let project = tempfile::tempdir().expect("temporary project should be created");
    std::fs::create_dir(project.path().join("src")).expect("minimal source directory");

    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(project.path().to_string_lossy().into_owned());
    app.navigation_workspace.work_resource_mode = WorkResourceMode::WorkspaceFiles;
    app.navigation_panels.show_diff = false;
    app.file_manager.show_file_manager = false;
    app.layout_drag.split_ratio = 0.37;
    app.chat_interaction.chat_panel_fullscreen = true;
    app.git.git_diff_fullscreen = true;
    app.preview_state.show_preview_fullscreen_overlay = true;
    let before = code_panel_snapshot(&app);

    let _ = work_resources::view(&app, WorkspaceMode::Work, false);

    assert_eq!(code_panel_snapshot(&app), before);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn work_resource_tabs_share_the_header_row_when_they_fit() {
    use crate::app::{resource_tabs, state::LayoutPreference};

    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.mobile_layout.select(LayoutPreference::Desktop);
    app.general_settings.desktop_locale = Default::default();
    let _ = resource_tabs::update(&mut app, resource_tabs::Event::New);
    let _ = resource_tabs::update(&mut app, resource_tabs::Event::New);
    assert!(matches!(app.navigation_workspace.work_resource_mode, WorkResourceMode::Dynamic(_)));

    let mut element = work_resources::view(&app, WorkspaceMode::Work, false);
    let mut tree = Tree::new(element.as_widget());
    let mut header_height = |width| {
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, VIEWPORT.height));
        let panel = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
        panel.children()[0].children()[0].size().height
    };
    assert_eq!(header_height(470.0), 42.0);
    assert!(header_height(300.0) > 42.0);
    assert_eq!(header_height(470.0), 42.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn shared_resource_panel_draws_in_work_and_code_modes_in_both_themes() {
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let project = tempfile::tempdir().expect("temporary project should be created");
    std::fs::create_dir(project.path().join("src")).expect("minimal source directory");
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(project.path().to_string_lossy().into_owned());

    app.navigation_panels.show_diff = true;
    app.file_manager.show_file_manager = true;
    for workspace_mode in [WorkspaceMode::Work, WorkspaceMode::Code] {
        app.navigation_mode.workspace_mode = workspace_mode;
        for theme in [Theme::Dark, Theme::Light] {
            for mode in [
                WorkResourceMode::Overview,
                WorkResourceMode::Subagents,
                WorkResourceMode::WorkspaceFiles,
                WorkResourceMode::Browser,
            ] {
                app.navigation_workspace.work_resource_mode = mode;
                app.navigation_workspace.code_resource_mode = mode;
                let mut element = work_resources::view(&app, workspace_mode, false);
                let limits = layout::Limits::new(Size::ZERO, VIEWPORT);
                let mut tree = Tree::new(element.as_widget());
                let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
                let viewport = Rectangle::with_size(VIEWPORT);
                element.as_widget().draw(
                    &tree,
                    &mut renderer,
                    &theme,
                    &renderer::Style::default(),
                    Layout::new(&node),
                    mouse::Cursor::Unavailable,
                    &viewport,
                );
            }
        }
    }
}
