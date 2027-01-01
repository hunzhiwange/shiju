use super::PreviewMessage;
use crate::app::{App, AppTab, FocusArea, Message, Screen, state::{WorkResourceMode, WorkspaceMode}};
use crate::app::message::ViewMessage;
use desktop_navigation::panel::tabs::EDITOR_TAB_ID;
use desktop_editor::preview::message::TabFileAction;
use desktop_editor::preview::tab::{self as domain, Appearance, Effect, HostAction, TabState};
use desktop_workspace::project_message::paths::relative_to_project;
use iced::Task;
use crate::app::{PreviewAutoSaveMode, PreviewTab};
use serde_json::{Map, Value};
use std::path::Path;

pub(crate) fn current_project(app: &App) -> Option<&str> {
    if crate::app::resource_tabs::active_file_path(app).is_some() {
        None
    } else {
        app.navigation_tabs.project_path.as_deref()
    }
}

pub(crate) fn documents(app: &App) -> (&[PreviewTab], Option<&str>) {
    let navigation = &app.navigation_tabs;
    if let Some(path) = crate::app::resource_tabs::active_file_path(app) {
        let tabs = if navigation.project_path.is_some() {
            &navigation.standalone_preview_tabs
        } else {
            &navigation.preview_tabs
        };
        (tabs, Some(path))
    } else {
        (&navigation.preview_tabs, navigation.active_preview_path.as_deref())
    }
}

pub(crate) fn active_document(app: &App) -> Option<&PreviewTab> {
    let (tabs, path) = documents(app);
    let path = path?;
    tabs.iter().find(|tab| tab.path == path)
}

pub(crate) fn notice<'a>(app: &'a App, path: &str) -> Option<&'a desktop_i18n::format::Message> {
    let notices = if current_project(app).is_some() {
        &app.preview_state.preview_messages
    } else {
        &app.preview_state.standalone_preview_messages
    };
    notices.get(path)
}

pub(crate) fn all_documents_mut(
    navigation: &mut desktop_navigation::panel::tabs::State,
) -> impl Iterator<Item = &mut PreviewTab> {
    navigation.preview_tabs.iter_mut()
        .chain(&mut navigation.standalone_preview_tabs)
        .chain(navigation.project_preview_tabs.values_mut().flatten())
}

pub(crate) fn document_slots<'a>(
    navigation: &'a mut desktop_navigation::panel::tabs::State,
    resource_path: Option<&str>,
) -> (&'a mut Vec<PreviewTab>, &'a mut Option<String>) {
    let (tabs, active) = if resource_path.is_some() && navigation.project_path.is_some() {
        (&mut navigation.standalone_preview_tabs, &mut navigation.standalone_preview_active_path)
    } else {
        (&mut navigation.preview_tabs, &mut navigation.active_preview_path)
    };
    if let Some(path) = resource_path && active.as_deref() != Some(path) {
        *active = Some(path.to_owned());
    }
    (tabs, active)
}

pub(super) fn state(app: &mut App) -> TabState<'_> {
    let resource_path = crate::app::resource_tabs::active_file_path(app).map(str::to_owned);
    let project = current_project(app).map(str::to_owned);
    let state = state_for_project(app, project.as_deref()).expect("active preview state");
    if resource_path.is_some() && *state.active_preview_path != resource_path {
        *state.active_preview_path = resource_path;
    }
    state
}

fn state_for_project<'a>(app: &'a mut App, project_path: Option<&str>) -> Option<TabState<'a>> {
    let navigation = &mut app.navigation_tabs;
    let (preview_tabs, active_preview_path) = if navigation.project_path.as_deref() == project_path {
        (&mut navigation.preview_tabs, &mut navigation.active_preview_path)
    } else if let Some(path) = project_path {
        let tabs = navigation.project_preview_tabs.get_mut(path)?;
        let active = navigation.project_preview_active_path.entry(path.to_owned()).or_default();
        (tabs, active)
    } else {
        (&mut navigation.standalone_preview_tabs, &mut navigation.standalone_preview_active_path)
    };
    Some(TabState {
        project_path: project_path.map(str::to_owned),
        save_state: &mut app.preview_state.save_state,
        active_preview_path,
        preview_tabs,
        preview_context_target: &mut app.preview_state.preview_context_target,
        preview_trace_back: &mut app.preview_state.preview_trace_back,
        preview_trace_forward: &mut app.preview_state.preview_trace_forward,
        preview_trace_navigating: &mut app.preview_state.preview_trace_navigating,
        pending_preview_goto: &mut app.preview_state.pending_preview_goto,
        preview_messages: if project_path.is_some() {
            &mut app.preview_state.preview_messages
        } else {
            &mut app.preview_state.standalone_preview_messages
        },
        preview_auto_save_mode: &mut app.preview_state.preview_auto_save_mode,
        show_preview_context_menu: &mut app.preview_state.show_preview_context_menu,
        preview_context_menu_pos: &mut app.preview_state.preview_context_menu_pos,
        preview_nav_popup: &mut app.preview_state.preview_nav_popup,
        preview_tab_menu_path: &mut navigation.preview_tab_menu_path,
        preview_tab_menu_pos: &mut navigation.preview_tab_menu_pos,
    })
}

pub(crate) fn reload_after_replace(root: &str, tab: &PreviewTab) -> Task<Message> {
    run_effects(
        Task::done(Effect::Load { path: tab.path.clone(), tab_id: tab.scroll_id.clone() }),
        Some(root.to_owned()),
    )
}

pub(crate) fn finish_io(
    app: &mut App,
    project_path: Option<&str>,
    load_tab_id: Option<&iced::widget::Id>,
    message: PreviewMessage,
) -> Task<Message> {
    if let Some(id) = load_tab_id
        && !state_for_project(app, project_path).is_some_and(|state| {
            state.preview_tabs.iter().any(|tab| &tab.scroll_id == id && !tab.is_dirty)
        })
    {
        return Task::none();
    }
    if project_path == current_project(app) {
        return update(app, message);
    }
    let appearance = appearance(app);
    let mut pending_goto = None;
    let mut actions = Vec::new();
    let task = if let Some(mut state) = state_for_project(app, project_path) {
        state.pending_preview_goto = &mut pending_goto;
        domain::update(&mut state, appearance, &mut actions, message)
    } else {
        Task::none()
    };
    let toasts = Task::batch(actions.into_iter().filter_map(|action| match action {
        HostAction::Toast { success, source, arguments } => Some(show_toast(app, success, source, arguments)),
        _ => None,
    }));
    Task::batch([toasts, run_effects(task, project_path.map(str::to_owned))])
}

fn save_for_project(app: &mut App, project_path: Option<&str>, path: String) -> Task<Message> {
    let Some(mut state) = state_for_project(app, project_path) else {
        return Task::none();
    };
    run_effects(domain::save_file(&mut state, path, false), project_path.map(str::to_owned))
}

pub(crate) fn save_all(app: &mut App) -> Task<Message> {
    let project = current_project(app).map(str::to_owned);
    let paths: Vec<_> = documents(app).0.iter().filter(|tab| tab.is_dirty)
        .map(|tab| tab.path.clone()).collect();
    Task::batch(paths.into_iter().map(|path| save_for_project(app, project.as_deref(), path)))
}

pub(crate) fn auto_save_due(app: &mut App, project_path: Option<&str>, tab_id: iced::widget::Id, revision: u64) -> Task<Message> {
    let appearance = appearance(app);
    let Some(mut state) = state_for_project(app, project_path) else {
        return Task::none();
    };
    let task = domain::update(
        &mut state, appearance, &mut Vec::new(),
        PreviewMessage::AutoSaveDelayElapsed { tab_id, revision },
    );
    run_effects(task, project_path.map(str::to_owned))
}

pub(crate) struct EditorFocus {
    project_path: Option<String>,
    tab_id: iced::widget::Id,
    canvas_focused: bool,
}

pub(in crate::app) fn visible_editor(app: &App) -> Option<&PreviewTab> {
    let resource = crate::app::resource_tabs::active_file_path(app).is_some();
    if app.navigation_panels.show_system_settings
        || (!resource && app.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile)
    {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if app.terminal.is_fullscreen
        || crate::app::digital_employees::is_fullscreen(app)
        || crate::app::shiju_apps::preview::is_fullscreen(app)
    {
        return None;
    }
    let visible = match app.navigation_tabs.screen {
        Screen::Preview => true,
        Screen::Project => resource || crate::app::views::project::work_resources::preview_visible(app),
        _ => false,
    };
    visible.then(|| active_document(app)).flatten().filter(|tab| tab.editor.markdown_preview().is_none())
}

pub(crate) fn focused_context(app: &App) -> Option<EditorFocus> {
    if app.preview_state.preview_auto_save_mode != PreviewAutoSaveMode::OnFocusChange {
        return None;
    }
    let tab = visible_editor(app)?;
    if tab.read_only || tab.truncated {
        return None;
    }
    Some(EditorFocus {
        project_path: current_project(app).map(str::to_owned),
        tab_id: tab.scroll_id.clone(),
        canvas_focused: tab.editor.inner.is_focused(),
    })
}

pub(crate) fn focus_context_changed(app: &mut App, previous: Option<EditorFocus>) -> Task<Message> {
    let Some(previous) = previous else { return Task::none(); };
    if app.preview_state.preview_auto_save_mode != PreviewAutoSaveMode::OnFocusChange {
        return Task::none();
    }
    if current_project(app) == previous.project_path.as_deref()
        && visible_editor(app).is_some_and(|tab| {
            tab.scroll_id == previous.tab_id && (!previous.canvas_focused || tab.editor.inner.is_focused())
        })
    {
        return Task::none();
    }
    editor_unfocused(app, previous.project_path.as_deref(), previous.tab_id)
}

pub(crate) fn editor_unfocused(app: &mut App, project_path: Option<&str>, tab_id: iced::widget::Id) -> Task<Message> {
    let active_id = active_document(app).map(|tab| tab.scroll_id.clone());
    let is_active = current_project(app) == project_path && active_id.as_ref() == Some(&tab_id);
    let Some(state) = state_for_project(app, project_path) else { return Task::none(); };
    let Some(tab) = state.preview_tabs.iter_mut().find(|tab| tab.scroll_id == tab_id) else {
        return Task::none();
    };
    tab.editor.lose_focus();
    let path = tab.path.clone();
    if is_active && app.focus_area == FocusArea::Preview {
        app.focus_area = FocusArea::None;
    }
    if app.preview_state.preview_auto_save_mode == PreviewAutoSaveMode::OnFocusChange {
        save_for_project(app, project_path, path)
    } else {
        Task::none()
    }
}

pub(crate) fn window_unfocused(app: &mut App) -> Task<Message> {
    match app.preview_state.preview_auto_save_mode {
        PreviewAutoSaveMode::OnFocusChange => {
            let Some(path) = visible_editor(app).map(|tab| tab.path.clone()) else { return Task::none(); };
            let project = current_project(app).map(str::to_owned);
            save_for_project(app, project.as_deref(), path)
        }
        PreviewAutoSaveMode::OnWindowChange => {
            let current = app.navigation_tabs.project_path.clone();
            let projects: Vec<_> = std::iter::once(current.clone())
                .chain(current.is_some().then_some(None))
                .chain(app.navigation_tabs.project_preview_tabs.keys().cloned().map(Some))
                .collect();
            let appearance = appearance(app);
            Task::batch(projects.into_iter().filter_map(|project| {
                let mut state = state_for_project(app, project.as_deref())?;
                let task = domain::update(&mut state, appearance.clone(), &mut Vec::new(), PreviewMessage::WindowUnfocused);
                Some(run_effects(task, project))
            }))
        }
        _ => Task::none(),
    }
}

fn show_toast(app: &mut App, success: bool, source: &'static str, arguments: Vec<String>) -> Task<Message> {
    let kind = if success { crate::app::state::ToastKind::Success } else { crate::app::state::ToastKind::Error };
    app.show_localized_toast(kind, source, arguments.into_iter().map(Into::into).collect())
}

fn appearance(app: &App) -> Appearance {
    Appearance {
        theme: app.effective_editor_theme(),
        font_size: app.preview_state.current_font_size,
        line_height: app.preview_state.current_line_height,
        locale: app.general_settings.desktop_locale,
        cursor_position: app.cursor_position,
    }
}
pub fn update(app: &mut App, message: PreviewMessage) -> Task<Message> {
    update_in_surface(app, message, false, None)
}

pub(super) fn file_action(app: &mut App, path: &str, action: TabFileAction) -> Task<Message> {
    domain::dismiss_preview_popup_menus(&mut state(app));
    let Some(tab) = documents(app).0.iter().find(|tab| tab.path == path && !tab.read_only)
    else {
        return Task::none();
    };
    let root = tab.standalone_project_root.as_deref().or(current_project(app));
    let absolute = Path::new(path).is_absolute()
        || matches!(path.as_bytes(), [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', ..])
        || path.starts_with(r"\\");
    let absolute_path = || match root.filter(|_| !absolute) {
        Some(root) => Path::new(root).join(path).to_string_lossy().into_owned(),
        None => path.to_owned(),
    };
    match action {
        TabFileAction::CopyPath => iced::clipboard::write(absolute_path()),
        TabFileAction::CopyRelativePath => {
            let text = if absolute {
                root.and_then(|root| relative_to_project(root, path))
                    .unwrap_or_else(|| path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned())
            } else {
                path.replace('\\', "/")
            };
            iced::clipboard::write(text)
        }
        TabFileAction::RevealInFileTree => {
            let path = absolute_path();
            crate::app::message::project::file_tree::reveal_file(app, &path)
        }
        TabFileAction::RevealInFinder => {
            Task::done(Message::View(Box::new(ViewMessage::OpenPathInFinder(absolute_path()))))
        }
        #[cfg(not(target_arch = "wasm32"))]
        TabFileAction::OpenInTerminal => {
            if !crate::app::config::gateway_client_endpoint().is_loopback() {
                return show_toast(app, false, "远端终端只能通过网关 PTY 打开", vec![]);
            }
            let path = absolute_path();
            let Some(directory) = Path::new(&path).parent().filter(|dir| dir.is_absolute()) else {
                return show_toast(app, false, "无法打开终端：%s", vec![path]);
            };
            let project = root
                .map(str::to_owned)
                .unwrap_or_else(|| directory.to_string_lossy().into_owned());
            app.select_terminal_project(project);
            crate::app::message::project::file_tree::open_terminal_at(app, directory.to_path_buf())
        }
    }
}

pub(crate) fn ensure_standalone_tab(app: &mut App) {
    if !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == EDITOR_TAB_ID) {
        app.navigation_tabs.open_tabs.push(AppTab {
            id: EDITOR_TAB_ID.to_owned(),
            title: desktop_i18n::I18n::new(app.general_settings.desktop_locale)
                .__("文件编辑器")
                .to_owned(),
            screen: Screen::Preview,
            project_path: None,
        });
    }
}

pub(super) fn open_active_in_standalone(app: &mut App) -> Task<Message> {
    if app.navigation_tabs.screen != Screen::Project {
        return Task::none();
    }
    let Some(tab) = active_document(app).filter(|tab| !tab.read_only) else {
        return Task::none();
    };
    if crate::app::resource_tabs::active_file_path(app).is_some() {
        let path = tab.path.clone();
        return open_standalone(app, path, None, None, None);
    }
    if tab.is_dirty {
        return show_toast(app, false, "有未保存的修改", vec![]);
    }
    let project_root = app.navigation_tabs.project_path.clone();
    let mut path = std::path::PathBuf::from(&tab.path);
    if path.is_relative() {
        let Some(root) = project_root.as_deref() else {
            return Task::none();
        };
        path = std::path::Path::new(root).join(path);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let cursor = Some(tab.editor.cursor_position());
    #[cfg(target_arch = "wasm32")]
    let cursor = None;
    let content = tab.content.clone();
    open_standalone(app, path.to_string_lossy().into_owned(), cursor, Some(&content), project_root)
}

pub(crate) fn open_resource(app: &mut App, path: String, root: Option<String>) -> Task<Message> {
    load_resource(app, path, root, true)
}

pub(crate) fn load_background_resource(app: &mut App, path: String, root: Option<String>) -> Task<Message> {
    load_resource(app, path, root, false)
}

fn load_resource(app: &mut App, path: String, root: Option<String>, focus: bool) -> Task<Message> {
    let appearance = appearance(app);
    let mut actions = Vec::new();
    let mut state = state_for_project(app, None).expect("standalone editor storage");
    let background = if focus {
        domain::dismiss_preview_popup_menus(&mut state);
        None
    } else {
        Some((state.active_preview_path.take(), state.pending_preview_goto.take()))
    };
    let task = domain::update(&mut state, appearance, &mut actions, PreviewMessage::Open(path.clone()));
    if let Some(tab) = state.preview_tabs.iter_mut().find(|tab| tab.path == path)
        && tab.standalone_project_root.is_none()
    {
        tab.standalone_project_root = root.clone();
    }
    if let Some((selected, pending)) = background {
        *state.active_preview_path = selected;
        *state.pending_preview_goto = pending;
    } else {
        app.preview_state.editor_popover = None;
        app.focus_area = FocusArea::Preview;
    }
    run_effects_with_root(task, None, root)
}

pub(crate) fn close_resource(app: &mut App, path: String) -> Task<Message> {
    let appearance = appearance(app);
    let mut state = state_for_project(app, None).expect("standalone editor storage");
    let task = domain::update(&mut state, appearance, &mut Vec::new(), PreviewMessage::Close(path));
    run_effects(task, None)
}

pub(crate) fn open_standalone(
    app: &mut App,
    path: String,
    cursor: Option<(usize, usize)>,
    saved_content: Option<&str>,
    project_root: Option<String>,
) -> Task<Message> {
    domain::dismiss_preview_popup_menus(&mut state(app));
    app.navigation_tabs.switch_preview_project(None);
    if app.navigation_tabs.preview_tabs.iter().any(|tab| {
        tab.path == path && !tab.is_dirty && saved_content.is_some_and(|text| text != tab.content)
    }) {
        let _ = update(app, PreviewMessage::Close(path.clone()));
    }
    app.preview_state.pending_preview_goto =
        cursor.map(|(line, column)| (path.clone(), line, column));
    let task = update_in_surface(
        app,
        PreviewMessage::Open(path.clone()),
        true,
        project_root.clone(),
    );
    if let Some(project_root) = project_root
        && let Some(tab) = app.navigation_tabs.preview_tabs.iter_mut().find(|tab| tab.path == path)
    {
        tab.standalone_project_root = Some(project_root);
    }
    task
}

fn update_in_surface(
    app: &mut App,
    message: PreviewMessage,
    standalone: bool,
    load_root: Option<String>,
) -> Task<Message> {
    let opening = if let PreviewMessage::Open(path) = &message { Some(path.clone()) } else { None };
    domain::prepare_popover(&mut app.preview_state.editor_popover, &message);
    let in_project = app.navigation_tabs.screen == Screen::Project && !standalone;
    let reveal_work_resources = opening.is_some()
        && in_project
        && app.navigation_mode.workspace_mode == WorkspaceMode::Work
        && !crate::app::views::project::work_resources::preview_visible(app);
    let mut save_task = Task::none();
    if opening.is_some() {
        app.subagents.close_separate();
        if !in_project {
            app.navigation_tabs.switch_preview_project(None);
        }
        if reveal_work_resources {
            app.navigation_workspace.show_workspace_files();
        }
        if in_project && app.navigation_mode.workspace_mode == WorkspaceMode::Code {
            app.navigation_workspace.code_resources_hidden = false;
            app.navigation_workspace.code_resource_mode = WorkResourceMode::WorkspaceFiles;
            app.chat_interaction.chat_panel_fullscreen = false;
            app.chat_interaction.chat_panel_half_fullscreen = false;
        }
        if !standalone {
            let mut fields = Map::new();
            if app.file_manager.file_manager_show_changes {
                app.file_manager.file_manager_show_changes = false;
                fields.insert("file_manager_show_changes".into(), Value::Bool(false));
            }
            if !app.file_manager.show_file_manager {
                app.file_manager.show_file_manager = true;
                fields.insert("show_file_manager".into(), Value::Bool(true));
            }
            save_task = app.save_desktop_preferences(fields);
            app.navigation_panels.show_diff = true;
        }
    }
    let auto_save_mode = if let PreviewMessage::AutoSaveModeChanged(mode) = &message {
        #[cfg(not(target_arch = "wasm32"))] app.note_startup_setting_edit("preview_auto_save");
        Some(*mode)
    } else { None };
    if matches!(message, PreviewMessage::PathSegmentClicked(..) | PreviewMessage::TabRightClicked(..)) { app.git.git_diff_context_menu = None; }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(message, PreviewMessage::PathSegmentClicked(..) | PreviewMessage::TabRightClicked(..) | PreviewMessage::CloseNavPopup) {
        super::lsp::clear_lsp_hover(app);
        super::lsp::clear_lsp_completion(app, matches!(message, PreviewMessage::PathSegmentClicked(..)));
    }
    let appearance = appearance(app);
    let mut actions = Vec::new();
    let opened_resource = opening.is_none() && crate::app::resource_tabs::active_file_path(app).is_some();
    let project = if opening.is_some() || standalone {
        app.navigation_tabs.project_path.clone()
    } else {
        current_project(app).map(str::to_owned)
    };
    let mut state = if opening.is_some() || standalone {
        state_for_project(app, project.as_deref()).expect("active preview state")
    } else {
        state(app)
    };
    let task = domain::update(&mut state, appearance, &mut actions, message);
    let mut tasks = Vec::new();
    for action in actions {
        match action {
            HostAction::FocusPreview => app.focus_area = FocusArea::Preview,
            HostAction::SyncLsp(path) => {
                #[cfg(not(target_arch = "wasm32"))] super::lsp::sync_lsp_for_path(app, &path);
                #[cfg(target_arch = "wasm32")] let _ = path;
            }
            HostAction::Toast { success, source, arguments } => tasks.push(show_toast(app, success, source, arguments)),
        }
    }
    tasks.push(run_effects_with_root(task, project, load_root).map(move |message| match message {
        Message::Preview(preview) if opened_resource => match *preview {
            PreviewMessage::Open(path) => {
                crate::app::resource_tabs::message(crate::app::resource_tabs::Event::OpenEditorPath(path))
            }
            preview => Message::Preview(Box::new(preview)),
        },
        message => message,
    }));
    if let Some(mode) = auto_save_mode { tasks.push(crate::app::config::update_system_settings_config_async(move |system| system.preview_auto_save = mode)); }
    if opening.is_some() {
        if in_project {
            if reveal_work_resources { tasks.push(Task::done(Message::View(Box::new(ViewMessage::WorkResourceModeSelected(WorkResourceMode::WorkspaceFiles))))); }
        } else {
            ensure_standalone_tab(app);
            app.navigation_tabs.active_tab_id = Some(EDITOR_TAB_ID.to_owned());
            app.navigation_tabs.screen = Screen::Preview;
        }
    }
    tasks.push(save_task);
    Task::batch(tasks)
}

fn run_effects(task: Task<Effect>, project_path: Option<String>) -> Task<Message> {
    run_effects_with_root(task, project_path, None)
}

fn run_effects_with_root(task: Task<Effect>, project_path: Option<String>, load_root: Option<String>) -> Task<Message> {
    task.then(move |effect| match effect {
        Effect::Preview(message) => Task::done(Message::Preview(Box::new(message))),
        Effect::GotoRetry(line, col) => {
            let message = Message::Preview(Box::new(PreviewMessage::EditorEvent(iced_code_editor::Message::GotoPosition(line, col))));
            Task::done(message.clone()).chain(crate::app::message::after(std::time::Duration::from_millis(24), message))
        }
        Effect::Load { path, tab_id } => {
            let project_path = project_path.clone();
            let root = load_root.clone().or_else(|| project_path.clone());
            Task::future(async move {
                let result = domain::load_preview_text_content(
                    crate::app::gateway_client(), root, path.clone(),
                ).await;
                Message::PreviewIoFinished {
                    project_path,
                    load_tab_id: Some(Box::new(tab_id)),
                    message: Box::new(match result {
                        Ok((content, truncated)) => PreviewMessage::OpenLoaded { path, content, truncated },
                        Err(error) => PreviewMessage::OpenFailed { path, error },
                    }),
                }
            })
        }
        Effect::Save { path, content, notify, root } => {
            let project_path = project_path.clone();
            Task::future(async move {
                let result = domain::persist_preview_file(
                    crate::app::gateway_client(), root.or_else(|| project_path.clone()), path.clone(), content.clone(),
                ).await;
                Message::PreviewIoFinished {
                    project_path,
                    load_tab_id: None,
                    message: Box::new(PreviewMessage::SaveFileFinished { path, content, notify, result }),
                }
            })
        }
    })
}
#[cfg(test)]
#[path = "tab_tests.rs"]
mod tests;
