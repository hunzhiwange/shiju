use super::file_preview;
use crate::app::App;
use crate::app::git_workbench::{Event, Project, files, update};
use desktop_i18n::I18n;
use iced::advanced::{Layout, layout, renderer, renderer::Headless, widget::Tree};
use iced::{Font, Pixels, Rectangle, Size, Theme, mouse};

#[test]
fn markdown_link_opens_the_target_in_the_same_checkout() {
    use crate::app::message::preview::{self, PreviewMessage};

    let mut app = App::new().0;
    app.navigation_tabs.screen = crate::app::Screen::GitWorkbench;
    app.git_workbench.projects = vec![Project {
        id: "demo".into(),
        name: "Demo".into(),
        directory: "/repo".into(),
    }];
    app.git_workbench.selected = Some("demo".into());
    let _ = files::open_file(&mut app.git_workbench, "docs/说明.md".into(), None);
    let _ = preview::update(&mut app, PreviewMessage::DocumentLink("../src/lib.rs#L12".into()));
    let target = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(target.path(), Some("src/lib.rs"));
    assert_eq!(target.location, Some((12, 1)));
    assert!(app.navigation_tabs.preview_tabs.is_empty());
}

#[test]
fn reveal_preview_waits_for_nested_checkout_folders() {
    use desktop_editor::preview::message::TabFileAction;
    use vw_api_file::file::{FileNodeDto, FileNodeKind};

    let mut app = App::new().0;
    let root = std::env::temp_dir().join("shiju-workbench-tree-test");
    let target = "src/ui/main.rs";
    let absolute = root.join(target).to_string_lossy().into_owned();
    let root = root.to_string_lossy().into_owned();
    app.navigation_tabs.screen = crate::app::Screen::GitWorkbench;
    app.git_workbench.projects = vec![Project { id: "demo".into(), name: "Demo".into(), directory: root.clone() }];
    app.git_workbench.selected = Some("demo".into());
    app.git_workbench.files.root = Some(root.clone());
    let _ = files::open_file(&mut app.git_workbench, target.to_owned(), None);
    let id = app.git_workbench.files.active_preview().unwrap().id;
    let _ = files::open_file(&mut app.git_workbench, "other.rs".into(), None);
    let active = app.git_workbench.files.active_preview().unwrap().id;

    let _ = files::update(&mut app, files::Event::PreviewFileAction(id, TabFileAction::RevealInFileTree));
    assert!(app.git_workbench.files.show_all_files);
    assert!(!app.git_workbench.files.interaction.file_tree_selection.contains(&root, &absolute));

    for (directory, entry, kind) in [
        ("", "src", FileNodeKind::Directory),
        ("src", "src/ui", FileNodeKind::Directory),
        ("src/ui", target, FileNodeKind::File),
    ] {
        let file = FileNodeDto {
            path: entry.into(),
            name: entry.rsplit('/').next().unwrap().into(),
            kind,
            size_bytes: None,
            children: None,
        };
        let _ = files::update(&mut app, files::Event::FolderReady(0, directory.into(), Ok(vec![file])));
    }

    assert!(app.git_workbench.files.interaction.file_tree_selection.contains(&root, &absolute));
    assert_eq!(app.git_workbench.files.active_preview().unwrap().id, active);
}

#[test]
fn changes_refresh_after_delete_preserves_manual_collapse() {
    use desktop_file_tree::ProjectMessage;

    let mut app = App::new().0;
    app.git_workbench.files.root = Some("/project".into());
    let refresh = |paths: &[&str]| {
        files::Event::RemoteChangesReady(Ok(paths.iter().map(|path| (*path).to_owned()).collect()))
    };
    let _ = files::update(&mut app, refresh(&["docs/a.md", "docs/b.md", "removed/a.rs"]));
    assert!(app.git_workbench.files.expanded.contains("chg:docs"));
    let toggle = || files::Event::Tree(ProjectMessage::ToggleTreeDir("chg:docs".into()));
    let _ = files::update(&mut app, toggle());
    let _ = files::update(&mut app, refresh(&["docs/b.md", "new/file.rs"]));
    assert!(!app.git_workbench.files.expanded.contains("chg:docs"));
    assert!(app.git_workbench.files.expanded.contains("chg:new"));

    let _ = files::update(&mut app, refresh(&[]));
    let _ = files::update(&mut app, refresh(&["docs/b.md"]));
    assert!(!app.git_workbench.files.expanded.contains("chg:docs"));

    let _ = files::update(&mut app, toggle());
    let _ = files::update(&mut app, refresh(&["docs/b.md"]));
    assert!(app.git_workbench.files.expanded.contains("chg:docs"));
}

#[test]
fn all_files_filter_includes_unopened_directories_and_preserves_expansion() {
    use desktop_file_tree::{ProjectMessage, model::build_recursive_file_tree};

    let mut app = App::new().0;
    let root = "/project";
    app.git_workbench.files.root = Some(root.into());
    app.git_workbench.files.show_all_files = true;
    app.git_workbench.files.tree.children.entry("pkg".into()).or_default();

    let filter = |query: &str| files::Event::Tree(ProjectMessage::FileManagerFilterChanged(query.into()));
    let _ = files::update(&mut app, filter(".go"));
    let paths = ["pkg/deep/main.go".into(), "pkg/deep/README.md".into()];
    let _ = files::update(&mut app, files::Event::FilterIndexReady(0, Ok(build_recursive_file_tree(&paths))));
    let visible = app.git_workbench.files.visible_paths(root);
    assert!(visible.iter().any(|path| path.ends_with("main.go")));
    assert!(!visible.iter().any(|path| path.ends_with("README.md")));

    let _ = files::update(&mut app, filter(""));
    assert!(app.git_workbench.files.expanded.is_empty());
    assert!(!app.git_workbench.files.visible_paths(root).iter().any(|path| path.ends_with("main.go")));
}

#[test]
fn parent_listing_keeps_cached_children_until_their_own_listing_arrives() {
    use vw_api_file::file::{FileNodeDto, FileNodeKind};

    let mut app = App::new().0;
    app.git_workbench.files.root = Some("/project".into());
    app.git_workbench.files.tree = desktop_file_tree::model::build_file_tree_model(
        "/project", &["/project/src/new.rs".into(), "/project/gone/file".into()],
    );
    let src = FileNodeDto {
        path: "src".into(),
        name: "src".into(),
        kind: FileNodeKind::Directory,
        size_bytes: None,
        children: None,
    };
    let _ = files::update(&mut app, files::Event::FolderReady(0, String::new(), Ok(vec![src])));
    let children = &app.git_workbench.files.tree.children;
    assert_eq!(children["src"].files, ["src/new.rs"]);
    assert!(!children.contains_key("gone"));
    let _ = files::update(&mut app, files::Event::FolderReady(0, "src".into(), Ok(vec![])));
    assert!(app.git_workbench.files.tree.children["src"].files.is_empty());
}

#[tokio::test]
async fn file_preview_reconciles_loading_content_errors_and_tab_switches() {
    let mut app = App::new().0;
    app.preview_state.preview_auto_save_mode = crate::app::PreviewAutoSaveMode::Off;
    app.git_workbench.projects =
        vec![Project { id: "demo".into(), name: "Demo".into(), directory: "/tmp/demo".into() }];
    app.git_workbench.selected = Some("demo".into());
    app.git_workbench.files.root = Some("/tmp/demo".into());
    app.git_workbench.repo = Some("/tmp/demo".into());
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(13.0), Some("tiny-skia"))
            .await
            .expect("headless renderer");
    let mut tree = Tree::empty();
    let size = Size::new(550.0, 420.0);
    let theme = Theme::Light;
    let mut render = |app: &App| {
        let mut view = file_preview(i18n, &app.git_workbench, super::Tab::Combined, &theme);
        tree.diff(view.as_widget());
        let node = view.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        view.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style { text_color: theme.palette().text },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &Rectangle::with_size(size),
        );
    };
    let dispatch = |app: &mut App, event| {
        let epoch = app.git_workbench.epoch;
        let _ = update(app, Event::Files(epoch, event));
    };

    let tree = |event| files::Event::Tree(event);
    use desktop_file_tree::ProjectMessage;
    let select_tree_file = || {
        tree(ProjectMessage::FileTreeSelected {
            project_path: "/tmp/demo".into(),
            path: "/tmp/demo/a.rs".into(),
            directory: false,
            modifiers: iced::keyboard::Modifiers::empty(),
        })
    };
    dispatch(&mut app, tree(ProjectMessage::FileManagerShowChanges(false)));
    assert!(app.git_workbench.show_editor);
    assert!(app.git_workbench.files.show_all_files);
    dispatch(&mut app, select_tree_file());
    let first = app.git_workbench.files.active_preview().unwrap().id;
    render(&app);
    dispatch(
        &mut app,
        files::Event::Opened(first, Ok(files::LoadedPreview::Text("fn main() {}".into(), false))),
    );
    let preview = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(preview.editor().unwrap().editor.content(), "fn main() {}");
    render(&app);
    use desktop_editor::components::preview_panel::view::{
        Message as Tool, options::EditorPopover,
    };
    dispatch(&mut app, files::Event::EditorTool(first, Tool::TogglePopover(EditorPopover::Help)));
    assert_eq!(app.git_workbench.files.editor_popover, Some(EditorPopover::Help));
    render(&app);
    dispatch(&mut app, files::Event::EditorTool(first, Tool::OpenReplace));
    assert_eq!(app.git_workbench.files.editor_popover, None);
    assert!(
        app.git_workbench
            .files
            .active_preview()
            .unwrap()
            .editor()
            .unwrap()
            .editor
            .inner
            .is_dialog_open()
    );
    dispatch(
        &mut app,
        files::Event::Editor(first, iced_code_editor::Message::Paste("// edit\n".into())),
    );
    app.git_workbench.git.git_repository.history = true;
    dispatch(&mut app, tree(ProjectMessage::FileManagerShowChanges(true)));
    assert!(!app.git_workbench.show_editor);
    assert!(!app.git_workbench.git.git_repository.history);
    assert!(!app.git_workbench.files.show_all_files);
    let preview = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(preview.id, first);
    assert!(preview.editor().unwrap().dirty);

    let _ = files::preview_diff_file(&mut app, "/tmp/demo/a.rs".into());
    assert!(app.git_workbench.show_editor);
    app.git_workbench.git.git_repository.history = true;
    app.git_workbench.git.git_focused_file = None;
    dispatch(&mut app, tree(ProjectMessage::OpenChangedFile("a.rs".into())));
    assert!(!app.git_workbench.show_editor);
    assert!(!app.git_workbench.git.git_repository.history);
    assert_eq!(app.git_workbench.git.git_focused_file.as_deref(), Some("a.rs"));
    assert!(app.git_workbench.git.expanded_files_set.contains("a.rs"));
    assert!(!app.git_workbench.files.show_all_files);

    dispatch(&mut app, tree(ProjectMessage::FileManagerShowChanges(false)));
    let preview = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(preview.id, first);
    assert!(preview.editor().unwrap().dirty);
    assert!(app.git_workbench.show_editor);
    assert!(app.git_workbench.files.show_all_files);

    let _ = files::open_file(&mut app.git_workbench, "docs/说明.md".into(), None);
    let second = app.git_workbench.files.active_preview().unwrap().id;
    render(&app);
    dispatch(&mut app, files::Event::Opened(second, Err("Unable to read file".into())));
    render(&app);
    dispatch(&mut app, files::Event::SelectPreview(first));
    render(&app);

    let _ = files::open_file(&mut app.git_workbench, "docs/说明.md".into(), Some((1, 1)));
    let tab = app.git_workbench.files.active_preview().unwrap();
    assert_eq!(tab.id, second);
    assert_eq!(app.git_workbench.files.previews.len(), 2);
    render(&app);
    dispatch(&mut app, files::Event::Opened(second, Err("Stale request".into())));
    assert!(app.git_workbench.files.active_preview().unwrap().content.is_none());
    dispatch(
        &mut app,
        files::Event::Opened(second + 1, Ok(files::LoadedPreview::Text("# 说明\n".into(), false))),
    );
    assert!(matches!(app.git_workbench.files.active_preview().unwrap().content, Some(Ok(_))));
    render(&app);
    dispatch(&mut app, files::Event::EditorTool(second, Tool::ToggleMarkdownPreview));
    dispatch(
        &mut app,
        files::Event::Editor(second, iced_code_editor::Message::Paste("ignored".into())),
    );
    let editor = &app.git_workbench.files.active_preview().unwrap().editor().unwrap().editor;
    let (source, document) = editor.markdown_preview().unwrap();
    assert_eq!(source, "# 说明\n");
    assert!(!document.is_empty());
    assert_eq!(editor.content(), source);
    render(&app);
    dispatch(&mut app, files::Event::EditorTool(second, Tool::OpenReplace));
    let editor = &app.git_workbench.files.active_preview().unwrap().editor().unwrap().editor;
    assert!(editor.markdown_preview().is_none());
    assert!(editor.inner.is_dialog_open());
    render(&app);
    dispatch(&mut app, files::Event::ClosePreview(second));
    assert_eq!(app.git_workbench.files.active_preview().unwrap().id, first);
    render(&app);
    let _ = files::open_file(&mut app.git_workbench, "details/target.PNG".into(), None);
    let image_id = app.git_workbench.files.active_preview().unwrap().id;
    let handle = iced::widget::image::Handle::from_rgba(1, 1, vec![255u8; 4]);
    dispatch(&mut app, files::Event::Opened(image_id, Ok(files::LoadedPreview::Image(handle))));
    let image = app.git_workbench.files.active_preview().unwrap();
    assert!(matches!(image.content, Some(Ok(files::PreviewContent::Image(_)))));
    assert!(image.editor().is_none());
    render(&app);
    dispatch(&mut app, files::Event::ClosePreview(image_id));
    dispatch(&mut app, files::Event::ClosePreview(first));
    assert_eq!(app.git_workbench.files.closing_preview_id, Some(first));
    dispatch(&mut app, files::Event::ConfirmClosePreview(true));
    assert!(app.git_workbench.files.active_preview().is_none());
    render(&app);

    let _ = files::preview_snapshot(
        &mut app,
        "snapshot-key".into(),
        "README.MARKDOWN".into(),
        "README.MARKDOWN @ revision".into(),
        "# 历史版本".into(),
    );
    let snapshot = app.git_workbench.files.active_preview().unwrap();
    assert!(snapshot.editor().is_none());
    let snapshot_id = snapshot.id;
    render(&app);
    dispatch(&mut app, files::Event::EditorTool(snapshot_id, Tool::ToggleMarkdownPreview));
    let snapshot = app.git_workbench.files.active_preview().unwrap();
    let content = snapshot.content.as_ref().unwrap().as_ref().unwrap();
    assert!(content.markdown_preview().is_some());
    assert!(snapshot.editor().is_none());
    render(&app);
}

#[test]
fn unified_header_supports_project_dropdown_branch_state_and_bottom_terminal_toggle() {
    let dir = tempfile::tempdir().expect("temp repo");
    let _repo = git2::Repository::init(dir.path()).expect("init git repo");
    let repo_dir = dir.path().to_string_lossy().into_owned();

    let mut app = App::new().0;
    app.navigation_tabs.screen = crate::app::Screen::GitWorkbench;
    app.git_workbench.projects = vec![Project {
        id: "p1".into(),
        name: "DemoRepo".into(),
        directory: repo_dir.clone(),
    }];
    app.git_workbench.selected = Some("p1".into());

    let _ = update(&mut app, Event::ProjectPickerChanged(true));
    assert!(app.git_workbench.project_picker_open());
    let _ = super::view(&app, super::Tab::Combined);

    let _ = update(&mut app, Event::ToggleBottomTerminal(Some(repo_dir.clone())));
    assert!(app.terminal.is_visible);
    assert_eq!(app.terminal_project_path(), Some(repo_dir.as_str()));
    assert!(super::super::bottom_terminal_visible_for(&app, Some(repo_dir.as_str())));

    let _ = update(&mut app, Event::ToggleBottomTerminal(Some(repo_dir.clone())));
    assert!(!app.terminal.is_visible);

    app.navigation_tabs.screen = crate::app::Screen::Project;
    app.navigation_tabs.project_path = Some(repo_dir.clone());
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;
    app.navigation_workspace.work_resource_fullscreen = true;

    let _ = update(
        &mut app,
        Event::InlineBranchesReady(
            repo_dir.clone(),
            Ok((Some("main".into()), vec!["main".into(), "dev".into()])),
        ),
    );
    assert_eq!(app.git.selected_branch.as_deref(), Some("main"));
    assert_eq!(app.git.branches, vec!["main".to_string(), "dev".to_string()]);

    let _ = update(&mut app, Event::ToggleBottomTerminal(Some(repo_dir.clone())));
    assert!(!app.navigation_workspace.work_resource_fullscreen);
    assert!(app.terminal.is_visible);
    assert!(super::super::bottom_terminal_visible_for(&app, Some(repo_dir.as_str())));

    let _ = crate::app::components::git_panel::view(&app);
    app.git.switching_branch = true;
    let _ = crate::app::components::git_panel::view(&app);
}
