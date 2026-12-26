use crate::app::message::{SearchMessage, ViewMessage, preview};
use crate::app::message::view::panel::{self, tabs, work_browser};
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::views::project::work_resources;
use crate::app::{App, Message, Screen};
use desktop_navigation::panel::tabs::TabCloseScope;
use iced::{Element, Point, Task};
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

mod note_batch;
mod note_files;
mod note_markdown;
pub(crate) mod memos;
mod note_window;
pub(crate) mod stickies;
mod persistence;
pub(crate) use persistence::{clear_for_gateway_change, mark_changed, restore, sync};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use persistence::{promoted_target, restore_promoted};
mod ui;
pub(crate) use ui::{strip, tab_icon};
#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub enum Event {
    New,
    NewMain,
    AppMenu(u64, usize, Point),
    Launch(u64, desktop_apps_ui::apps_tiles::Event),
    #[cfg(not(target_arch = "wasm32"))]
    FilePicked(u64, String),
    #[cfg(not(target_arch = "wasm32"))]
    TerminalFolderPicked(u64, Result<Option<String>, String>),
    Select(u64),
    Close(u64),
    CloseTabs(u64, TabCloseScope),
    Move { id: u64, to: usize },
    AddressChanged(u64, String),
    OpenAddress(u64),
    OpenTerminal(u64),
    OpenUsage(u64),
    ShowStickies,
    ShowMemos,
    OpenMemos(u64),
    Memo(memos::Action),
    MemoWindow(iced::window::Id, memos::Action),
    OpenStickies(u64),
    Sticky(stickies::Action),
    OpenFile(u64),
    OpenEditorPath(String),
    ContextMenu(u64, Point),
    More,
    DismissMenu,
    Promote(u64),
}

#[derive(Default)]
pub(crate) struct State {
    next_id: u64,
    tabs: Vec<Tab>,
    preferences_loaded: bool,
    dirty_projects: HashSet<String>,
    menu: Option<Menu>,
    memos: memos::State,
    stickies: stickies::State,
    last_work_mode: WorkResourceMode,
    last_code_mode: WorkResourceMode,
}

struct Tab {
    id: u64,
    project: Option<String>,
    promoted: bool,
    kind: Kind,
}

enum Kind {
    New(String),
    DeferredBrowser(reqwest::Url),
    Browser(Box<work_browser::DynamicBrowser>),
    Terminal(Option<u64>),
    Usage,
    Memos,
    Stickies,
    File(String),
}

#[derive(Clone, Copy)]
enum Menu {
    Tab(u64, Point),
    App(u64, usize, Point),
    More,
}

pub(crate) fn message(event: Event) -> Message {
    Message::View(ViewMessage::ResourceTab(event))
}

fn find(app: &App, id: u64) -> Option<&Tab> {
    app.resource_tabs.tabs.iter().find(|tab| tab.id == id)
}

pub(crate) fn file_path(app: &App, id: u64) -> Option<&str> {
    match &find(app, id)?.kind {
        Kind::File(path) => Some(path),
        _ => None,
    }
}

fn find_mut(app: &mut App, id: u64) -> Option<&mut Tab> {
    app.resource_tabs.tabs.iter_mut().find(|tab| tab.id == id)
}

fn panel_tabs(app: &App) -> impl DoubleEndedIterator<Item = &Tab> {
    app.resource_tabs
        .tabs
        .iter()
        .filter(|tab| !tab.promoted && tab.project == app.navigation_tabs.project_path)
}

pub(crate) fn has_panel_tabs(app: &App) -> bool {
    panel_tabs(app).next().is_some()
}

fn panel_available(app: &App) -> bool {
    app.navigation_tabs.screen == Screen::Project
        && app.mobile_layout.mode() == LayoutMode::Desktop
        && !app.navigation_panels.show_system_settings
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn shortcut(
    app: &App,
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<Message> {
    use iced::keyboard::{Key, Modifiers};

    let Key::Character(key) = key else { return None };
    if app.mobile_layout.mode() != LayoutMode::Desktop || app.navigation_panels.show_system_settings
    {
        return None;
    }
    let panel = panel_available(app) && active_promoted(app).is_none();
    let command = modifiers == Modifiers::COMMAND;
    let command_shift = modifiers == (Modifiers::COMMAND | Modifiers::SHIFT);
    let action = if command && key.eq_ignore_ascii_case("t") {
        message(if panel { Event::New } else { Event::NewMain })
    } else if panel && command_shift && key.eq_ignore_ascii_case("b") {
        Message::View(ViewMessage::ToggleWorkspacePanel)
    } else if panel
        && command_shift
        && key.eq_ignore_ascii_case("f")
        && work_resources::panel_visible(app, app.navigation_mode.workspace_mode)
    {
        Message::View(ViewMessage::WorkResourceFullscreenToggled)
    } else {
        return None;
    };

    (!crate::app::webview_runtime::overlay_obscures_webview(app, true)).then_some(action)
}

pub(crate) fn panel_owns(app: &App, id: u64) -> bool {
    find(app, id)
        .is_some_and(|tab| !tab.promoted && tab.project == app.navigation_tabs.project_path)
}

pub(crate) fn last_fixed_mode(app: &App, mode: WorkspaceMode) -> WorkResourceMode {
    match mode {
        WorkspaceMode::Work => app.resource_tabs.last_work_mode,
        WorkspaceMode::Code => app.resource_tabs.last_code_mode,
    }
}

pub(crate) fn active_promoted(app: &App) -> Option<u64> {
    tabs::active_work_resource_tab(app).filter(|&id| find(app, id).is_some_and(|tab| tab.promoted))
}

fn active(app: &App) -> Option<u64> {
    if let Some(id) = active_promoted(app) {
        return Some(id);
    }
    let WorkResourceMode::Dynamic(id) =
        work_resources::selected_mode(app, app.navigation_mode.workspace_mode)
    else {
        return None;
    };
    (panel_available(app) && work_resources::tab_visible(app, WorkResourceMode::Dynamic(id)))
        .then_some(id)
}

fn active_file(app: &App) -> Option<&Tab> {
    if app.navigation_panels.show_system_settings {
        return None;
    }
    find(app, active(app)?).filter(|tab| matches!(tab.kind, Kind::File(_)))
}

pub(crate) fn active_file_path(app: &App) -> Option<&str> {
    match &active_file(app)?.kind {
        Kind::File(path) => Some(path),
        _ => None,
    }
}

pub(crate) fn sync_file_editor(app: &mut App, previous: Option<&str>) -> Task<Message> {
    let current = active_file_path(app);
    if current == previous {
        return Task::none();
    }
    let current = current.map(str::to_owned);
    preview::dismiss_preview_popup_menus(app);
    app.preview_state.editor_popover = None;
    #[cfg(not(target_arch = "wasm32"))]
    preview::lsp::clear_lsp_hover(app);
    #[cfg(not(target_arch = "wasm32"))]
    preview::lsp::clear_lsp_completion(app, false);
    let Some(path) = current else { return Task::none() };
    if let Some(tab) = preview::tab::active_document(app) {
        #[cfg(not(target_arch = "wasm32"))]
        let needs_lsp = tab.lsp_server_key.is_none() && preview::tab::notice(app, &path).is_none();
        #[cfg(target_arch = "wasm32")]
        let _ = tab;
        app.focus_area = crate::app::FocusArea::Preview;
        #[cfg(not(target_arch = "wasm32"))]
        if needs_lsp {
            preview::lsp::sync_lsp_for_path(app, &path);
        }
        return Task::none();
    }
    let root = active_file(app).and_then(|tab| tab.project.clone());
    preview::tab::open_resource(app, path, root)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn active_terminal(app: &App) -> Option<(u64, Option<u64>)> {
    if app.navigation_panels.show_system_settings {
        return None;
    }
    let id = active(app)?;
    let tab = find(app, id).filter(|tab| tab.project == app.navigation_tabs.project_path)?;
    match &tab.kind {
        Kind::Terminal(group) => Some((id, *group)),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn bind_terminal_group(app: &mut App, id: u64, group: u64) {
    if let Some(Tab { kind: Kind::Terminal(binding), .. }) = find_mut(app, id) {
        *binding = Some(group);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn clear_closed_terminal_groups(app: &mut App, directory: Option<&str>, closed: &[u64]) {
    for tab in app.resource_tabs.tabs.iter_mut().filter(|tab| tab.project.as_deref() == directory) {
        if let Kind::Terminal(group) = &mut tab.kind
            && group.is_some_and(|id| {
                closed.contains(&id) && app.terminal.groups().all(|(live, _)| live != id)
            })
        {
            *group = None;
        }
    }
}

pub(crate) fn active_browser_tab_id(app: &App) -> Option<u64> {
    active(app).filter(|&id| dynamic_browser(app, id).is_some())
}

pub(crate) fn dynamic_browser(app: &App, id: u64) -> Option<&work_browser::DynamicBrowser> {
    match &find(app, id)?.kind {
        Kind::Browser(browser) => Some(browser),
        _ => None,
    }
}

pub(crate) fn dynamic_browser_mut(
    app: &mut App,
    id: u64,
) -> Option<&mut work_browser::DynamicBrowser> {
    match &mut find_mut(app, id)?.kind {
        Kind::Browser(browser) => Some(browser),
        _ => None,
    }
}

pub(crate) fn browser_ids(app: &App) -> impl Iterator<Item = u64> + '_ {
    app.resource_tabs
        .tabs
        .iter()
        .filter_map(|tab| matches!(tab.kind, Kind::Browser(_)).then_some(tab.id))
}

pub(crate) fn menu_open(app: &App) -> bool {
    matches!(app.resource_tabs.menu, Some(Menu::App(id, ..)) if active_promoted(app) == Some(id))
        || (panel_available(app)
            && active_promoted(app).is_none()
            && work_resources::panel_visible(app, app.navigation_mode.workspace_mode)
            && matches!(app.resource_tabs.menu, Some(Menu::Tab(..) | Menu::More)))
        || app.navigation_panels.tab_context_menu.is_some()
        || matches!(
            app.navigation_panels.active_menu,
            Some(crate::app::message::view::MenuType::TabOverflow
                | crate::app::message::view::MenuType::ProjectTabs)
        )
}

pub(crate) fn title(app: &App, id: u64) -> String {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    match find(app, id).map(|tab| &tab.kind) {
        Some(Kind::DeferredBrowser(url)) => url.host_str().unwrap_or_else(|| i18n.__("浏览器")),
        Some(Kind::Browser(browser)) => {
            return browser
                .state
                .title
                .clone()
                .or_else(|| browser.state.page_host())
                .unwrap_or_else(|| i18n.__("浏览器").to_owned());
        }
        Some(Kind::Terminal(_)) => i18n.__("终端"),
        Some(Kind::Usage) => i18n.__("用量"),
        Some(Kind::Memos) => i18n.__("备忘录"),
        Some(Kind::Stickies) => i18n.__("便签"),
        Some(Kind::File(path)) => path.rsplit('/').next().unwrap_or(path),
        _ => i18n.__("新建标签页"),
    }
    .to_owned()
}

pub(crate) fn view(app: &App, id: u64) -> Element<'_, Message> {
    match find(app, id).map(|tab| &tab.kind) {
        Some(Kind::New(address)) => ui::new_tab(app, id, address),
        Some(Kind::Browser(_)) => work_browser::view_dynamic(app, id),
        #[cfg(not(target_arch = "wasm32"))]
        Some(Kind::Terminal(_)) => crate::app::components::terminal_panel::resource_view(app),
        Some(Kind::Usage) => crate::app::views::usage::view(app),
        Some(Kind::Memos) => memos::view(app),
        Some(Kind::Stickies) => stickies::view(app),
        Some(Kind::File(_)) => crate::app::components::preview_panel::view(app),
        _ => iced::widget::Space::new().into(),
    }
}

impl State {
    fn push(&mut self, project: Option<String>, kind: Kind) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.tabs.push(Tab { id, project, promoted: false, kind });
        id
    }
}

fn insert(app: &mut App, kind: Kind) -> u64 {
    let id = app.resource_tabs.push(app.navigation_tabs.project_path.clone(), kind);
    mark_changed(app, id);
    id
}

fn replace_launcher(app: &mut App, id: u64, replacement: Kind) {
    if let Some(Tab { kind: kind @ Kind::New(_), .. }) = find_mut(app, id) {
        *kind = replacement;
        mark_changed(app, id);
    }
}

fn select_panel(app: &mut App, id: u64) -> Task<Message> {
    let mode = app.navigation_mode.workspace_mode;
    let selected = work_resources::selected_mode(app, mode);
    if !matches!(selected, WorkResourceMode::Dynamic(_)) {
        match mode {
            WorkspaceMode::Work => app.resource_tabs.last_work_mode = selected,
            WorkspaceMode::Code => app.resource_tabs.last_code_mode = selected,
        }
    }
    panel::work_workspace::update(
        app,
        ViewMessage::WorkResourceModeSelected(WorkResourceMode::Dynamic(id)),
    )
}

fn select(app: &mut App, id: u64) -> Task<Message> {
    if find(app, id).is_some_and(|tab| tab.promoted) {
        tabs::update(app, ViewMessage::TabSelected(tabs::work_resource_tab_id(id)))
    } else {
        select_panel(app, id)
    }
}

fn promote(app: &mut App, id: u64) -> Task<Message> {
    mark_changed(app, id);
    if let Some(browser) = dynamic_browser_mut(app, id) {
        browser.state.code_viewport = None;
    }
    show_main_tab(app, id)
}

fn show_main_tab(app: &mut App, id: u64) -> Task<Message> {
    let title = title(app, id);
    let Some(tab) = find_mut(app, id) else { return Task::none() };
    tab.promoted = true;
    let project = tab.project.clone();
    tabs::show_work_resource_tab(app, id, title, project)
}

pub(crate) fn can_demote(app: &App, id: u64) -> bool {
    app.mobile_layout.mode() == LayoutMode::Desktop
        && find(app, id).is_some_and(|tab| tab.project.is_some())
}

pub(crate) fn demote(app: &mut App, id: u64) -> Task<Message> {
    if let Some(browser) = dynamic_browser_mut(app, id) {
        browser.state.code_viewport = None;
    }
    let Some(tab) = find_mut(app, id) else { return Task::none() };
    tab.promoted = false;
    mark_changed(app, id);
    if panel_available(app) && panel_owns(app, id) { select_panel(app, id) } else { Task::none() }
}

pub(crate) fn remove(app: &mut App, id: u64) -> Task<Message> {
    let Some(index) = app.resource_tabs.tabs.iter().position(|tab| tab.id == id) else { return Task::none() };
    mark_changed(app, id);
    let removed = app.resource_tabs.tabs.remove(index);
    if app.search.file_target == Some(desktop_search::FileTarget::NewTab(id)) {
        app.search.dismiss();
    }
    let replacement = app.resource_tabs.tabs[index..]
        .iter()
        .chain(app.resource_tabs.tabs[..index].iter().rev())
        .find(|tab| !tab.promoted && tab.project == removed.project)
        .map(|tab| WorkResourceMode::Dynamic(tab.id));
    if app.navigation_workspace.work_resource_mode == WorkResourceMode::Dynamic(id) {
        app.navigation_workspace.work_resource_mode =
            replacement.unwrap_or(app.resource_tabs.last_work_mode);
    }
    if app.navigation_workspace.code_resource_mode == WorkResourceMode::Dynamic(id) {
        app.navigation_workspace.code_resource_mode =
            replacement.unwrap_or(app.resource_tabs.last_code_mode);
    }
    match removed.kind {
        Kind::File(path) => preview::tab::close_resource(app, path),
        #[cfg(not(target_arch = "wasm32"))]
        Kind::Terminal(_) => {
            release_terminal_groups(app, id, removed.project.as_deref());
            Task::none()
        }
        _ => Task::none(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn release_terminal_groups(app: &mut App, id: u64, project: Option<&str>) {
    if project == app.terminal_project_path() {
        app.terminal.release_resource_groups(id);
    } else if let Some(terminal) = project.and_then(|path| app.terminals_by_project.get_mut(path)) {
        terminal.release_resource_groups(id);
    }
}

pub(crate) fn open_usage(app: &mut App) -> Task<Message> {
    panel::reset_usage_page(app);
    let existing = usage_tab(app, app.navigation_tabs.project_path.as_deref()).map(|tab| tab.id);
    let id = existing.unwrap_or_else(|| insert(app, Kind::Usage));
    if (active_promoted(app).is_some_and(|active| active != id) || !panel_available(app))
        && !find(app, id).is_some_and(|tab| tab.promoted)
    {
        return promote(app, id);
    }
    select(app, id)
}

fn usage_tab<'a>(app: &'a App, project: Option<&str>) -> Option<&'a Tab> {
    app.resource_tabs
        .tabs
        .iter()
        .find(|tab| tab.project.as_deref() == project && matches!(tab.kind, Kind::Usage))
}

fn open_usage_in_new(app: &mut App, id: u64) -> Task<Message> {
    panel::reset_usage_page(app);
    let Some(tab) = find(app, id).filter(|tab| matches!(tab.kind, Kind::New(_))) else {
        return Task::none();
    };
    let existing = usage_tab(app, tab.project.as_deref());
    match existing {
        Some(existing) if tab.promoted => {
            let existing_id = existing.id;
            let select = if existing.promoted {
                select(app, existing_id)
            } else {
                promote(app, existing_id)
            };
            let close = tabs::update(app, ViewMessage::TabClosed(tabs::work_resource_tab_id(id)));
            Task::batch([select, close])
        }
        Some(existing) => {
            let existing = existing.id;
            Task::batch([remove(app, id), select(app, existing)])
        }
        None => {
            replace_launcher(app, id, Kind::Usage);
            Task::none()
        }
    }
}

fn absolute_file_path(project: Option<&str>, path: &str) -> String {
    let windows_absolute = |path: &str| {
        matches!(path.as_bytes(), [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', ..])
            || path.starts_with(r"\\")
    };
    let windows = cfg!(windows) || windows_absolute(path) || project.is_some_and(windows_absolute);
    fn normalized(path: &str, windows: bool) -> Cow<'_, str> {
        if windows && path.contains('\\') {
            Cow::Owned(path.replace('\\', "/"))
        } else {
            Cow::Borrowed(path)
        }
    }
    let absolute = Path::new(path).is_absolute() || windows_absolute(path);
    let path = normalized(path, windows);
    if let Some(project) = project.filter(|_| !absolute) {
        let root = normalized(project, windows);
        return format!("{}/{}", root.trim_end_matches('/'), path.trim_start_matches("./"));
    }
    path.into_owned()
}

pub(crate) fn open_file(app: &mut App, path: String, new_tab: Option<u64>) -> Task<Message> {
    if path.is_empty() || new_tab.is_some_and(|id| !new_tab_active(app, id)) {
        return Task::none();
    }

    let project = app.navigation_tabs.project_path.clone();
    let path = absolute_file_path(project.as_deref(), &path);
    if let Some((id, promoted, path, project)) = app.resource_tabs.tabs.iter().find_map(|tab| {
        match &tab.kind {
            Kind::File(open) if Path::new(open) == Path::new(&path) => {
                Some((tab.id, tab.promoted, open.clone(), tab.project.clone()))
            }
            _ => None,
        }
    }) {
        let select = if !promoted
            && (!panel_available(app) || !panel_owns(app, id) || active_promoted(app).is_some())
        {
            promote(app, id)
        } else {
            select(app, id)
        };
        let close = match new_tab {
            Some(launcher) if find(app, launcher).is_some_and(|tab| tab.promoted) => {
                tabs::update(app, ViewMessage::TabClosed(tabs::work_resource_tab_id(launcher)))
            }
            Some(launcher) => remove(app, launcher),
            None => Task::none(),
        };
        return Task::batch([select, close, preview::tab::open_resource(app, path, project)]);
    }

    let kind = Kind::File(path.clone());
    if let Some(id) = new_tab {
        replace_launcher(app, id, kind);
        return preview::tab::open_resource(app, path, project);
    }

    let id = insert(app, kind);
    let select = if panel_available(app) && active_promoted(app).is_none() {
        select_panel(app, id)
    } else {
        promote(app, id)
    };
    Task::batch([select, preview::tab::open_resource(app, path, project)])
}

fn new_tab_active(app: &App, id: u64) -> bool {
    active(app) == Some(id) && find(app, id).is_some_and(|tab| matches!(tab.kind, Kind::New(_)))
}

pub(crate) fn main_launcher_active(app: &App) -> bool {
    active_promoted(app).is_some_and(|id| new_tab_active(app, id))
}

fn launch(app: &mut App, id: u64, action: desktop_apps_ui::apps_tiles::Event) -> Task<Message> {
    let message = match action {
        desktop_apps_ui::apps_tiles::Event::OpenMostRecent => {
            let Some(path) = app.workspace_state.recent_projects.first() else {
                return Task::none();
            };
            Message::Project(crate::app::message::ProjectMessage::OpenRecentPressed(path.clone()))
        }
        action => crate::app::views::apps::tile_message(action),
    };
    let launcher = tabs::work_resource_tab_id(id);
    let count = app.navigation_tabs.open_tabs.len();
    let task = app.dispatch(message);
    let nav = &mut app.navigation_tabs;
    let Some(target) = nav.active_tab_id.as_ref().filter(|target| *target != &launcher) else {
        return task;
    };
    if nav.open_tabs.len() == count + 1
        && nav.open_tabs.last().is_some_and(|tab| &tab.id == target)
        && let Some(slot) = nav.open_tabs.iter().position(|tab| tab.id == launcher)
    {
        nav.open_tabs.swap(slot, count);
    }
    Task::batch([task, tabs::update(app, ViewMessage::TabClosed(launcher))])
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    // Background saves can complete while another tab's menu is open.
    match event {
        Event::Sticky(action) => return stickies::update(app, action),
        Event::Memo(action) => return memos::update(app, action),
        Event::MemoWindow(id, action) => return memos::update_at(app, Some(id), action),
        _ => {}
    }
    let previous_menu = app.resource_tabs.menu.take();
    match event {
        Event::ShowStickies | Event::ShowMemos => {
            app.navigation_panels.close_menu();
            let project = app.navigation_tabs.project_path.clone();
            let kind = if matches!(event, Event::ShowStickies) { Kind::Stickies } else { Kind::Memos };
            let existing = app.resource_tabs.tabs.iter().find(|tab| {
                tab.project == project && matches!(
                    (&tab.kind, &kind),
                    (Kind::Stickies, Kind::Stickies) | (Kind::Memos, Kind::Memos)
                )
            }).map(|tab| tab.id);
            let id = existing.unwrap_or_else(|| app.resource_tabs.push(project, kind));
            show_main_tab(app, id)
        }
        Event::NewMain => {
            app.navigation_panels.close_menu();
            let project = app.navigation_tabs.project_path.clone();
            let id = app.resource_tabs.push(project, Kind::New(String::new()));
            Task::batch([show_main_tab(app, id), ui::focus_address(id)])
        }
        Event::AppMenu(id, index, point)
            if active_promoted(app) == Some(id) && new_tab_active(app, id) =>
        {
            app.resource_tabs.menu = Some(Menu::App(id, index, point));
            Task::none()
        }
        Event::Launch(id, action)
            if active_promoted(app) == Some(id) && new_tab_active(app, id) =>
        {
            launch(app, id, action)
        }
        Event::New
            if cfg!(not(target_arch = "wasm32"))
                && panel_available(app)
                && active_promoted(app).is_none() =>
        {
            let id = insert(app, Kind::New(String::new()));
            Task::batch([select_panel(app, id), ui::focus_address(id)])
        }
        Event::Select(id) if panel_owns(app, id) => select_panel(app, id),
        Event::Close(id) if panel_owns(app, id) => remove(app, id),
        Event::Move { id, to } if panel_owns(app, id) => {
            let Some(target) = panel_tabs(app).nth(to).map(|tab| tab.id) else {
                return Task::none();
            };
            let tabs = &mut app.resource_tabs.tabs;
            if id != target
                && let Some(from) = tabs.iter().position(|tab| tab.id == id)
                && let Some(destination) = tabs.iter().position(|tab| tab.id == target)
            {
                let tab = tabs.remove(from);
                tabs.insert(destination, tab);
                mark_changed(app, id);
            }
            Task::none()
        }
        Event::CloseTabs(id, scope) if panel_owns(app, id) => {
            let ids: Vec<_> = panel_tabs(app).map(|tab| tab.id).collect();
            if let Some(index) = ids.iter().position(|&candidate| candidate == id) {
                let range = match scope {
                    TabCloseScope::Left => 0..index,
                    TabCloseScope::Right => index + 1..ids.len(),
                    TabCloseScope::All => 0..ids.len(),
                };
                return Task::batch(ids[range].iter().map(|&id| remove(app, id)));
            }
            Task::none()
        }
        Event::ContextMenu(id, anchor) if panel_owns(app, id) => {
            app.resource_tabs.menu = Some(Menu::Tab(id, anchor));
            Task::none()
        }
        Event::More if !matches!(previous_menu, Some(Menu::More)) => {
            app.resource_tabs.menu = Some(Menu::More);
            Task::none()
        }
        Event::Promote(id) if panel_owns(app, id) => promote(app, id),
        Event::AddressChanged(id, value) if active(app) == Some(id) => {
            if let Some(Tab { kind: Kind::New(address), .. }) = find_mut(app, id) {
                *address = value;
            }
            Task::none()
        }
        Event::OpenAddress(id) if active(app) == Some(id) => {
            let Some(Tab { kind: Kind::New(address), .. }) = find_mut(app, id) else {
                return Task::none();
            };
            let Some(url) = work_browser::normalize_tab_address(address) else {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "请输入有效的网址",
                    Vec::new(),
                );
            };
            replace_launcher(app, id, Kind::Browser(Box::default()));
            work_browser::open_dynamic(app, id, url)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenTerminal(id) if new_tab_active(app, id) => {
            if app.navigation_tabs.project_path.is_none() {
                if active_promoted(app) != Some(id) {
                    return Task::none();
                }
                if !crate::app::config::gateway_client_endpoint().is_loopback() {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "远端终端只能通过网关 PTY 打开",
                        vec![],
                    );
                }
                return Task::perform(
                    crate::app::workbench_projects::select_project_folder(),
                    move |result| message(Event::TerminalFolderPicked(id, result)),
                );
            }
            replace_launcher(app, id, Kind::Terminal(None));
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::TerminalFolderPicked(id, result)
            if active_promoted(app) == Some(id)
                && new_tab_active(app, id)
                && app.navigation_tabs.project_path.is_none()
                && crate::app::config::gateway_client_endpoint().is_loopback() =>
        {
            let path = match result {
                Ok(None) => return Task::none(),
                Ok(Some(path))
                    if crate::app::project_switcher::terminal_directory_available(app, &path) =>
                {
                    path
                }
                _ => {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "项目目录不存在或不可访问",
                        vec![],
                    );
                }
            };
            if let Some(rejected) =
                crate::app::workbench_projects::project_switch_rejection(app, &path)
            {
                return rejected;
            }
            let key = tabs::work_resource_tab_id(id);
            let Some(tab) = app.navigation_tabs.open_tabs.iter_mut().find(|tab| tab.id == key)
            else {
                return Task::none();
            };
            tab.project_path = Some(path.clone());
            if let Some(tab) = find_mut(app, id) {
                tab.project = Some(path);
            }
            replace_launcher(app, id, Kind::Terminal(None));
            select(app, id)
        }
        Event::OpenUsage(id) if active(app) == Some(id) => open_usage_in_new(app, id),
        Event::OpenMemos(id) if new_tab_active(app, id) => {
            replace_launcher(app, id, Kind::Memos);
            memos::activate(app)
        }
        Event::OpenStickies(id) if new_tab_active(app, id) => {
            replace_launcher(app, id, Kind::Stickies);
            stickies::activate(app)
        }
        Event::OpenFile(id) if new_tab_active(app, id) => {
            #[cfg(not(target_arch = "wasm32"))]
            if app.navigation_tabs.project_path.is_none() {
                if !crate::app::config::gateway_client_endpoint().is_loopback() {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "请先打开项目",
                        vec![],
                    );
                }
                return Task::perform(desktop_workspace::basic::pick_file(), move |path| {
                    path.map_or(Message::None, |path| message(Event::FilePicked(id, path)))
                });
            }
            crate::app::message::search::update(
                app,
                SearchMessage::OpenFiles(desktop_search::FileTarget::NewTab(id)),
            )
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::FilePicked(id, path)
            if app.navigation_tabs.project_path.is_none()
                && crate::app::config::gateway_client_endpoint().is_loopback() =>
        {
            open_file(app, path, Some(id))
        }
        Event::OpenEditorPath(path) if active_file(app).is_some() => open_file(app, path, None),
        _ => Task::none(),
    }
}
