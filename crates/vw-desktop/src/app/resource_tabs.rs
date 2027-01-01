use crate::app::message::{SearchMessage, ViewMessage, preview};
use crate::app::message::view::panel::{self, tabs, work_browser};
use crate::app::state::{LayoutMode, WorkResourceMode, WorkspaceMode};
use crate::app::views::project::work_resources;
use crate::app::{App, Message, Screen};
use desktop_navigation::panel::tabs::{TabCloseScope, parse_work_resource_tab_id};
use desktop_ui_controls::tab_panes::GridAction;
use desktop_ui_controls::text_editor_context_menu::{NoteRequest, NoteTarget};
use iced::{Element, Point, Task};
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

pub(crate) mod apps;
pub(crate) mod board;
pub(crate) mod chat;
mod note_batch;
mod note_tabs;
mod note_files;
mod note_markdown;
pub(crate) mod memos;
mod note_window;
pub(crate) mod stickies;
#[cfg(not(target_arch = "wasm32"))]
mod pages;
mod persistence;
#[cfg(not(target_arch = "wasm32"))]
mod shortcuts;
pub(crate) use persistence::{clear_for_gateway_change, mark_changed, restore, sync};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use persistence::{activate_visible_resources, promoted_target, restore_promoted};
mod ui;
pub(crate) mod visible;
pub(crate) use ui::{home_search, strip, tab_icon};
#[cfg(test)]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn replace_note_image(
    app: &mut App,
    kind: &str,
    target: u64,
    old: &gateway_desktop_settings::note_files::Attachment,
    replacement: gateway_desktop_settings::note_files::Attachment,
) -> Option<Task<Message>> {
    match kind {
        "memos" => memos::replace_image(&mut app.resource_tabs.memos, target, old, replacement),
        "stickies" => {
            stickies::replace_image(&mut app.resource_tabs.stickies, target, old, replacement)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaneMenu {
    SplitButton,
    Blank(Point),
    Title(Point),
}

#[derive(Debug, Clone)]
pub enum Event {
    New,
    NewMain,
    HomeSearch(bool),
    SplitMain(String, iced::widget::pane_grid::Direction),
    NewSubtab(String),
    PaneGrid(iced::widget::Id, GridAction),
    FocusPane(iced::widget::Id, String),
    CloseSubtab(String),
    ClosePane(String),
    CloseSubtabs(String, TabCloseScope),
    Rename(String),
    Duplicate(String),
    PaneMenu(Option<(String, PaneMenu)>),
    AppMenu(u64, usize, Point),
    ShowProjects(u64),
    ProjectQuery(u64, String),
    OpenProject(u64, String),
    #[cfg(not(target_arch = "wasm32"))]
    OpenBoard(u64),
    #[cfg(not(target_arch = "wasm32"))]
    OpenPage(u64, gateway_desktop_settings::ResourcePage),
    #[cfg(not(target_arch = "wasm32"))]
    SwitchPage(u64, gateway_desktop_settings::ResourcePage),
    Launch(u64, desktop_apps_ui::apps_tiles::Event),
    #[cfg(not(target_arch = "wasm32"))]
    FilePicked(u64, String),
    #[cfg(not(target_arch = "wasm32"))]
    TerminalWorkspaceResolved(u64, u64, u64, Result<String, String>),
    Select(u64),
    Close(u64),
    CloseTabs(u64, TabCloseScope),
    Move { id: u64, to: usize },
    AddressChanged(u64, String),
    OpenAddress(u64),
    OpenChat(u64),
    ChatPreviewLoaded(chat::PreviewLoaded),
    ChatWorkspaceResolved(u64, u64, u64, Result<String, String>),
    OpenTerminal(u64),
    OpenUsage(u64),
    ShowStickies,
    ShowMemos,
    AddNote(NoteRequest),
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
    active_app: Option<(u64, apps::Page)>,
    pub(crate) boards: board::runtime::Runtime,
    preferences_loaded: bool,
    dirty_projects: HashSet<String>,
    menu: Option<Menu>,
    project_query: String,
    memos: memos::State,
    stickies: stickies::State,
    last_work_mode: WorkResourceMode,
    last_code_mode: WorkResourceMode,
}

pub(super) struct HomeSearch {
    id: u64,
    query: String,
}

impl HomeSearch {
    // Only actions that replace a launcher need a real tab. Menus and filtering stay on Home.
    fn opens_tab(&self, event: &Event) -> bool {
        match event {
            Event::OpenAddress(id)
            | Event::OpenChat(id)
            | Event::OpenTerminal(id)
            | Event::OpenUsage(id)
            | Event::OpenFile(id)
            | Event::OpenMemos(id)
            | Event::OpenStickies(id) => *id == self.id,
            #[cfg(not(target_arch = "wasm32"))]
            Event::OpenBoard(id) | Event::OpenPage(id, _) => *id == self.id,
            _ => false,
        }
    }
}

struct Tab {
    id: u64,
    project: Option<String>,
    board_project: Option<String>,
    promoted: bool,
    kind: Kind,
}

enum Kind {
    New(String),
    Chat(chat::State),
    App(apps::Page),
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
    Projects(u64),
    More,
}

pub(crate) fn add_note(target: NoteTarget, text: String) -> Message {
    message(Event::AddNote(NoteRequest { target, text }))
}

pub(crate) fn message(event: Event) -> Message {
    Message::View(Box::new(ViewMessage::ResourceTab(event)))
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

pub(crate) fn panel_available(app: &App) -> bool {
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

    if let Some(shortcut) = desktop_navigation::panel::tabs::TabShortcut::from_key(key, modifiers) {
        return shortcuts::action(app, shortcut);
    }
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
        Message::View(Box::new(ViewMessage::ToggleWorkspacePanel))
    } else if panel
        && command_shift
        && key.eq_ignore_ascii_case("f")
        && work_resources::panel_visible(app, app.navigation_mode.workspace_mode)
    {
        Message::View(Box::new(ViewMessage::WorkResourceFullscreenToggled))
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
fn local_terminal_group(app: &App, tab: &Tab, binding: Option<u64>) -> Option<u64> {
    // Panel tabs are shared by project. Group numbers only identify panes in one window.
    let terminal = if tab.project.as_deref() == app.terminal_project_path() {
        &app.terminal
    } else {
        app.terminals_by_project.get(tab.project.as_ref()?)?
    };
    terminal.resource_group()
        .filter(|&id| terminal.group_resource(id) == Some(tab.id))
        .or_else(|| binding.filter(|&id| terminal.group_resource(id) == Some(tab.id)))
        .or_else(|| terminal.group_ids_for_resource(Some(tab.id)).next())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn active_terminal(app: &App) -> Option<(u64, Option<u64>)> {
    if app.navigation_panels.show_system_settings {
        return None;
    }
    let id = active(app)?;
    let tab = find(app, id).filter(|tab| tab.project == app.navigation_tabs.project_path)?;
    match &tab.kind {
        Kind::Terminal(group) => Some((id, local_terminal_group(app, tab, *group))),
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
    browsers(app).map(|(id, _)| id)
}

pub(crate) fn browsers(app: &App) -> impl Iterator<Item = (u64, &work_browser::DynamicBrowser)> {
    app.resource_tabs.tabs.iter().filter_map(|tab| match &tab.kind {
        Kind::Browser(browser) => Some((tab.id, browser.as_ref())),
        _ => None,
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn browsers_mut(
    app: &mut App,
) -> impl Iterator<Item = (u64, &mut work_browser::DynamicBrowser)> {
    app.resource_tabs.tabs.iter_mut().filter_map(|tab| match &mut tab.kind {
        Kind::Browser(browser) => Some((tab.id, browser.as_mut())),
        _ => None,
    })
}

pub(crate) fn menu_open(app: &App) -> bool {
    app.main_tabs.home_search.is_some()
        || matches!(app.resource_tabs.menu, Some(Menu::App(id, ..) | Menu::Projects(id)) if new_tab_active(app, id))
        || (panel_available(app)
            && active_promoted(app).is_none()
            && work_resources::panel_visible(app, app.navigation_mode.workspace_mode)
            && matches!(app.resource_tabs.menu, Some(Menu::Tab(..) | Menu::More)))
        || app.main_tabs.pane_menu.is_some()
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
        Some(Kind::App(page)) => i18n.__(page.label().0),
        Some(Kind::Chat(state)) => return chat::title(app, id, state),
        Some(Kind::Usage) => i18n.__("用量"),
        Some(Kind::Memos) => i18n.__("备忘录"),
        Some(Kind::Stickies) => i18n.__("便签"),
        Some(Kind::File(path)) => path.rsplit('/').next().unwrap_or(path),
        _ => i18n.__("新建标签页"),
    }
    .to_owned()
}

pub(crate) fn main_tab_view(app: &App) -> Element<'_, Message> {
    let nav = &app.navigation_tabs;
    if let Some(group) = nav.active_group() {
        return ui::group_view(app, group);
    }
    let id = nav.active_tab_id.as_deref();
    let content = app.view_tab_page(nav.screen, id);
    match id {
        Some(id) if pane_menu_target(app, id) => ui::single_tab_view(app, id, content),
        _ => content,
    }
}

pub(super) fn pane_menu_target(app: &App, id: &str) -> bool {
    if let Some(group) = app.navigation_tabs.active_group() {
        let Some(pane) = group.key(id).and_then(|key| group.panes.owner(key)) else {
            return false;
        };
        return group.panes.grid.maximized().is_none_or(|visible| visible == pane);
    }
    let nav = &app.navigation_tabs;
    nav.active_tab_id.as_deref() == Some(id)
        && desktop_navigation::panel::tabs::is_closable_main_tab(id)
        && nav.open_tabs.iter().any(|tab| tab.id == id && tab.screen.visible())
}

pub(crate) fn view(app: &App, id: u64) -> Element<'_, Message> {
    let tab = find(app, id);
    match tab.map(|tab| &tab.kind) {
        Some(Kind::New(address)) => ui::new_tab(app, id, address),
        Some(Kind::App(page)) => page.view(app, id),
        Some(Kind::Chat(state)) => chat::view(app, id, state),
        Some(Kind::Browser(_)) => work_browser::view_dynamic(app, id),
        #[cfg(not(target_arch = "wasm32"))]
        Some(Kind::Terminal(group)) => crate::app::components::terminal_panel::resource_view(
            app,
            tab.and_then(|tab| tab.project.as_deref()),
            tab.and_then(|tab| local_terminal_group(app, tab, *group)),
        ),
        Some(Kind::Usage) => crate::app::views::usage::session_view(app),
        Some(Kind::Memos) => memos::view(app, id),
        Some(Kind::Stickies) => stickies::view(app, id),
        Some(Kind::File(path)) => {
            crate::app::components::preview_panel::file_view(app, path, active(app) == Some(id))
        }
        _ => iced::widget::Space::new().into(),
    }
}

impl State {
    pub(super) fn contains_tab(&self, id: &str) -> bool {
        parse_work_resource_tab_id(id).is_some_and(|id| self.tabs.iter().any(|tab| tab.id == id))
    }

    fn reserve_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn push(&mut self, project: Option<String>, kind: Kind) -> u64 {
        let id = self.reserve_id();
        self.insert(id, project, kind);
        id
    }

    fn insert(&mut self, id: u64, project: Option<String>, kind: Kind) {
        self.tabs.push(Tab { id, project, board_project: None, promoted: false, kind });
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

#[cfg(not(target_arch = "wasm32"))]
fn open_terminal(app: &mut App, id: u64, project: &str) -> Task<Message> {
    if crate::app::config::gateway_client_endpoint().is_loopback()
        && !crate::app::project_switcher::terminal_directory_available(app, project)
    {
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "项目目录不存在或不可访问",
            vec![],
        );
    }
    // A click can arrive before window focus, when foreground synchronization is skipped.
    match crate::app::terminal::prepare_resource_group(app, id, project, None) {
        Ok(group) => {
            replace_launcher(app, id, Kind::Terminal(Some(group)));
            Task::none()
        }
        Err(error) => app.show_localized_toast(crate::app::state::ToastKind::Error, error, vec![]),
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
    let select = panel::work_workspace::update(
        app,
        ViewMessage::WorkResourceModeSelected(WorkResourceMode::Dynamic(id)),
    );
    #[cfg(not(target_arch = "wasm32"))]
    if app.main_windows.is_background_update() && active_terminal(app).is_some() {
        return Task::batch([select, crate::app::terminal::sync_resource_tab(app, true)]);
    }
    select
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
        && find(app, id).is_some_and(|tab| tab.project.is_some() && !matches!(tab.kind, Kind::Chat(_)))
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
        Kind::Memos => {
            app.resource_tabs.memos.close_tab(id);
            Task::none()
        }
        Kind::Stickies => {
            app.resource_tabs.stickies.close_tab(id);
            Task::none()
        }
        Kind::App(apps::Page::TaskBoard) => {
            board::runtime::remove(app, id);
            apps::activate(app)
        }
        Kind::File(path) if !standalone_editor_owns(app, &path) && !app.resource_tabs.tabs.iter().any(|tab| {
            matches!(&tab.kind, Kind::File(other) if Path::new(other) == Path::new(&path))
        }) => preview::tab::close_resource(app, path),
        #[cfg(not(target_arch = "wasm32"))]
        Kind::Terminal(_) => {
            release_terminal_groups(app, id, removed.project.as_deref());
            Task::none()
        }
        _ => Task::none(),
    }
}

fn standalone_editor_owns(app: &App, path: &str) -> bool {
    let nav = &app.navigation_tabs;
    let selected = if nav.screen == Screen::Preview {
        nav.active_preview_path.as_deref()
    } else {
        app.main_tabs.editor_selection.as_deref()
    };
    selected == Some(path) && nav.open_tabs.iter().any(|tab| tab.screen == Screen::Preview)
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
    let promoted = active_promoted(app).is_some() || !panel_available(app);
    if let Some(id) = usage_tab(app, app.navigation_tabs.project_path.as_deref(), promoted).map(|tab| tab.id) {
        return select(app, id);
    }
    let id = insert(app, Kind::Usage);
    if promoted { promote(app, id) } else { select_panel(app, id) }
}

fn usage_tab<'a>(app: &'a App, project: Option<&str>, promoted: bool) -> Option<&'a Tab> {
    app.resource_tabs.tabs.iter().find(|tab| {
        tab.promoted == promoted && tab.project.as_deref() == project && matches!(tab.kind, Kind::Usage)
    })
}

fn open_usage_in_new(app: &mut App, id: u64) -> Task<Message> {
    panel::reset_usage_page(app);
    let Some(tab) = find(app, id).filter(|tab| matches!(tab.kind, Kind::New(_))) else {
        return Task::none();
    };
    let existing = usage_tab(app, tab.project.as_deref(), tab.promoted);
    match existing {
        Some(existing) if tab.promoted => {
            let existing_id = existing.id;
            let select = select(app, existing_id);
            let close = tabs::close_pane(app, tabs::work_resource_tab_id(id));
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
    let in_panel = panel_available(app) && active_promoted(app).is_none();
    if let Some((id, path, project)) = app.resource_tabs.tabs.iter().find_map(|tab| {
        if tab.promoted == in_panel || (in_panel && tab.project != project) {
            return None;
        }
        match &tab.kind {
            Kind::File(open) if Path::new(open) == Path::new(&path) => {
                Some((tab.id, open.clone(), tab.project.clone()))
            }
            _ => None,
        }
    }) {
        let select = select(app, id);
        let close = match new_tab {
            Some(launcher) if find(app, launcher).is_some_and(|tab| tab.promoted) => {
                tabs::close_pane(app, tabs::work_resource_tab_id(launcher))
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
    let select = if in_panel {
        select_panel(app, id)
    } else {
        promote(app, id)
    };
    Task::batch([select, preview::tab::open_resource(app, path, project)])
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_bookmark(app: &mut App, url: String) -> Task<Message> {
    let id = insert(app, Kind::Browser(Box::default()));
    let select = promote(app, id);
    Task::batch([select, work_browser::open_dynamic(app, id, url)])
}

fn open_address(app: &mut App, id: u64, address: &str) -> Task<Message> {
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

fn new_tab_active(app: &App, id: u64) -> bool {
    active_launcher(app) == Some(id)
}

fn launcher_visible(app: &App, id: u64) -> bool {
    new_tab_active(app, id) || app.main_tabs.home_search.as_ref().is_some_and(|s| s.id == id)
}

pub(crate) fn active_launcher(app: &App) -> Option<u64> {
    active(app).filter(|&id| {
        find(app, id).is_some_and(|tab| {
            matches!(tab.kind, Kind::New(_))
                && (tab.promoted || tab.project == app.navigation_tabs.project_path)
        })
    })
}

pub(crate) fn main_tab_window_title(
    app: &App,
    nav: &desktop_navigation::panel::tabs::State,
) -> Option<String> {
    if nav.screen != crate::app::Screen::Project {
        return None;
    }
    let active_id = nav.active_tab_id.as_deref()?;
    let id = parse_work_resource_tab_id(active_id)?;
    let tab = find(app, id).filter(|tab| tab.promoted)?;
    if !nav.open_tabs.iter().any(|tab| tab.id == active_id) {
        return None;
    }
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let label = match tab.kind {
        Kind::New(_) => i18n.__("新建标签页"),
        Kind::Stickies => i18n.__("便签"),
        _ => return None,
    };
    Some(format!("{} - {label}", i18n.__("识矩")))
}

fn launch(app: &mut App, id: u64, action: desktop_apps_ui::apps_tiles::Event) -> Task<Message> {
    if panel_owns(app, id) {
        return apps::launch(app, id, action);
    }
    let message = match action {
        desktop_apps_ui::apps_tiles::Event::OpenMostRecent => {
            let Some(path) = app.workspace_state.recent_projects.first() else {
                return Task::none();
            };
            project_message(app, path.clone())
        }
        action => crate::app::views::apps::tile_message(action),
    };
    launch_message(app, id, message)
}

fn project_message(app: &App, path: String) -> Message {
    let (tab_id, _) = desktop_workspace::projects::project_tab(&path);
    if app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == tab_id) {
        Message::View(Box::new(ViewMessage::TabSelected(tab_id)))
    } else {
        Message::Project(Box::new(crate::app::message::ProjectMessage::OpenRecentPressed(path)))
    }
}

fn launch_message(app: &mut App, id: u64, message: Message) -> Task<Message> {
    if app.main_tabs.home_search.take_if(|search| search.id == id).is_some() {
        return app.dispatch(message);
    }
    if panel_owns(app, id) {
        return Task::none();
    }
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
        let target = target.clone();
        nav.open_tabs.swap(slot, count);
        nav.replace_pane(&launcher, &target);
        if let Some(alias) = app.main_tabs.aliases.remove(&launcher) {
            app.main_tabs.aliases.insert(target, alias);
        }
    }
    Task::batch([task, tabs::close_pane(app, launcher)])
}

pub(crate) fn can_duplicate(app: &App, source: &str) -> bool {
    duplicate_kind(app, source).is_some()
}

fn duplicate_kind(app: &App, source: &str) -> Option<Kind> {
    if let Some(id) = parse_work_resource_tab_id(source) {
        let tab = find(app, id)?;
        return Some(match &tab.kind {
            Kind::New(query) => Kind::New(query.clone()),
            Kind::DeferredBrowser(url) => Kind::DeferredBrowser(url.clone()),
            Kind::Browser(browser) => {
                let url = work_browser::normalize_tab_address(browser.state.navigation_url()?)?;
                Kind::DeferredBrowser(reqwest::Url::parse(&url).ok()?)
            }
            // Runtime handles and unsent conversation state belong to the original tab.
            Kind::Terminal(_) => Kind::Terminal(None),
            Kind::Chat(_) => Kind::Chat(Default::default()),
            Kind::App(page) => Kind::App(*page),
            Kind::Memos => Kind::Memos,
            Kind::Stickies => Kind::Stickies,
            // The editor and usage page reuse one tab per file or project.
            Kind::File(_) | Kind::Usage => return None,
        });
    }
    let tab = app.navigation_tabs.open_tabs.iter().find(|tab| tab.id == source)?;
    Some(Kind::App(match tab.screen {
        Screen::Knowledge => apps::Page::Knowledge,
        Screen::WorkflowTool => apps::Page::Workflow,
        Screen::ThirdPartyAgents => apps::Page::Agents,
        Screen::TaskBoard if tab.project_path.is_some() => apps::Page::TaskBoard,
        #[cfg(not(target_arch = "wasm32"))]
        Screen::CliWorkbench => apps::Page::Workbench,
        #[cfg(not(target_arch = "wasm32"))]
        Screen::GitWorkbench => apps::Page::Git(crate::app::git_workbench::Tab::from_id(source)?),
        _ => return None,
    }))
}

fn duplicate(app: &mut App, source: String) -> Task<Message> {
    let source_id = parse_work_resource_tab_id(&source);
    let panel = source_id.is_some_and(|id| panel_owns(app, id));
    let nav = &app.navigation_tabs;
    let grouped = nav.tab_group(&source).is_some();
    let main_index = nav.open_tabs.iter().position(|tab| tab.id == source && tab.screen.visible());
    if !panel && (main_index.is_none() || (grouped && !pane_menu_target(app, &source))) {
        return Task::none();
    }
    let Some(kind) = duplicate_kind(app, &source) else { return Task::none() };
    let original = source_id.and_then(|id| find(app, id));
    let board = original.and_then(|tab| tab.board_project.clone());
    let project = match original {
        Some(tab) => tab.project.clone(),
        None => main_index
            .and_then(|i| nav.open_tabs[i].project_path.clone())
            .or_else(|| nav.project_path.clone()),
    };
    let id = app.resource_tabs.push(project, kind);
    let added = tabs::work_resource_tab_id(id);
    if let Some(tab) = find_mut(app, id) {
        tab.board_project = board;
    }
    if let Some(alias) = app.main_tabs.aliases.get(&source).cloned() {
        app.main_tabs.aliases.insert(added.clone(), alias);
    }
    // Match terminal duplication: place the copy immediately after its source.
    if panel {
        let tabs = &mut app.resource_tabs.tabs;
        if let Some(index) = tabs.iter().position(|tab| Some(tab.id) == source_id) {
            tabs[index + 1..].rotate_right(1);
        }
        mark_changed(app, id);
        select_panel(app, id)
    } else if grouped {
        let open = add_subtab(app, source.clone(), id, None);
        if let Some(group) =
            app.navigation_tabs.tab_groups.iter_mut().find(|g| g.key(&source).is_some())
            && let (Some(anchor), Some(copy)) = (group.key(&source), group.key(&added))
        {
            group.panes.insert_after(anchor, copy);
        }
        open
    } else {
        let open = show_main_tab(app, id);
        let tabs = &mut app.navigation_tabs.open_tabs;
        if let Some(index) = main_index
            && tabs.last().is_some_and(|tab| tab.id == added)
        {
            tabs[index + 1..].rotate_right(1);
        }
        open
    }
}

fn close_subtabs(app: &mut App, id: &str, scope: TabCloseScope) -> Task<Message> {
    let Some(group) = app.navigation_tabs.active_group() else { return Task::none() };
    let Some(key) = group.key(id) else { return Task::none() };
    let mut closing: Vec<_> = scope
        .targets(group.panes.tabs_containing(key), key)
        .iter()
        .filter_map(|&key| group.id(key).map(str::to_owned))
        .collect();
    // Close the selected page last so background pages are never activated.
    closing.sort_by_key(|id| app.navigation_tabs.active_tab_id.as_ref() == Some(id));
    Task::batch(closing.into_iter().map(|id| tabs::close_pane(app, id)))
}

fn new_subtab(
    app: &mut App,
    source: String,
    direction: Option<iced::widget::pane_grid::Direction>,
) -> Task<Message> {
    app.main_tabs.pane_menu = None;
    app.navigation_panels.close_menu();
    let Some(tab) = app.navigation_tabs.open_tabs.iter().find(|tab| {
        tab.id == source && tab.screen.visible()
            && desktop_navigation::panel::tabs::is_closable_main_tab(&source)
    }) else { return Task::none() };
    let project = if tab.screen == Screen::Project || tab.project_path.is_some() {
        tab.project_path.clone()
    } else {
        app.navigation_tabs.project_path.clone()
    };
    let id = app.resource_tabs.push(project, Kind::New(String::new()));
    add_subtab(app, source, id, direction)
}

fn add_subtab(
    app: &mut App,
    source: String,
    id: u64,
    direction: Option<iced::widget::pane_grid::Direction>,
) -> Task<Message> {
    let open = show_main_tab(app, id);
    let added = tabs::work_resource_tab_id(id);
    if !app.navigation_tabs.add_subtab(&source, added.clone(), direction) {
        return Task::batch([open, tabs::update(app, ViewMessage::TabClosed(added))]);
    }
    if new_tab_active(app, id) {
        Task::batch([open, ui::focus_address(id)])
    } else {
        open
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    if let Some(search) = app.main_tabs.home_search.take_if(|s| s.opens_tab(&event)) {
        let project = app.navigation_tabs.project_path.clone();
        app.resource_tabs.insert(search.id, project, Kind::New(search.query));
        let open = show_main_tab(app, search.id);
        return Task::batch([open, update_event(app, event)]);
    }
    update_event(app, event)
}

fn update_event(app: &mut App, event: Event) -> Task<Message> {
    // Background saves can complete while another tab's menu is open.
    match event {
        Event::ChatPreviewLoaded(result) => return chat::loaded(app, result),
        Event::AddNote(request) => {
            return match request.target {
                NoteTarget::Memo => memos::quick_add(app, request.text),
                NoteTarget::Sticky => stickies::quick_add(app, request.text),
            };
        }
        Event::Sticky(action) => return stickies::update(app, action),
        Event::Memo(action) => return memos::update(app, action),
        Event::MemoWindow(id, action) => return memos::update_at(app, Some(id), action),
        _ => {}
    }
    let previous_menu = app.resource_tabs.menu.take();
    match event {
        Event::HomeSearch(true) if app.navigation_tabs.screen == Screen::Home => {
            app.navigation_panels.close_menu();
            app.navigation_tabs.home_recent_project_menu = None;
            let id = app.resource_tabs.reserve_id();
            app.main_tabs.home_search = Some(HomeSearch { id, query: String::new() });
            ui::focus_address(id)
        }
        Event::HomeSearch(false) => {
            app.main_tabs.home_search = None;
            Task::none()
        }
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
        Event::NewSubtab(source) => new_subtab(app, source, None),
        Event::SplitMain(source, direction) => new_subtab(app, source, Some(direction)),
        Event::FocusPane(instance, id) => {
            let nav = &app.navigation_tabs;
            if nav.active_tab_id.as_ref() == Some(&id)
                || !nav.active_group().is_some_and(|group| {
                    group.panes.instance == instance && group.visible_tabs().any(|tab| tab == id)
                })
            {
                return Task::none();
            }
            app.main_tabs.pane_menu = None;
            tabs::update(app, ViewMessage::TabSelected(id))
        }
        Event::PaneGrid(instance, action) => {
            let nav = &mut app.navigation_tabs;
            if !nav.active_group().is_some_and(|group| group.panes.instance == instance) {
                return Task::none();
            }
            app.main_tabs.content_changed = true;
            if let GridAction::Split(pane, direction) = action {
                let Some(source) = nav.active_group()
                    .filter(|group| group.panes.instance == instance)
                    .and_then(|group| group.selected(pane))
                    .map(str::to_owned)
                else { return Task::none() };
                return new_subtab(app, source, Some(direction));
            }
            let Some(id) = nav.update_group(&instance, action) else { return Task::none() };
            app.main_tabs.pane_menu = None;
            if nav.active_tab_id.as_ref() == Some(&id) {
                Task::none()
            } else {
                tabs::update(app, ViewMessage::TabSelected(id))
            }
        }
        Event::CloseSubtab(id)
            if app.navigation_tabs.tab_group(&id).is_some()
                || (app.navigation_tabs.active_tab_id.as_ref() == Some(&id)
                    && desktop_navigation::panel::tabs::is_closable_main_tab(&id)) =>
        {
            app.main_tabs.pane_menu = None;
            app.navigation_panels.close_menu();
            tabs::close_pane(app, id)
        }
        Event::ClosePane(id) => {
            app.main_tabs.pane_menu = None;
            if !app.navigation_tabs.active_group().is_some_and(|group| group.panes.grid.len() > 1) {
                return Task::none();
            }
            close_subtabs(app, &id, TabCloseScope::All)
        }
        Event::CloseSubtabs(id, scope) => {
            app.main_tabs.pane_menu = None;
            close_subtabs(app, &id, scope)
        }
        Event::Rename(id) => {
            app.main_tabs.pane_menu = None;
            app.rename_main_tab(crate::app::main_tabs::Rename::Start(id))
        }
        Event::Duplicate(id) => {
            app.main_tabs.pane_menu = None;
            duplicate(app, id)
        }
        Event::PaneMenu(menu) => {
            app.main_tabs.pane_menu = None;
            let Some((id, point)) = menu else { return Task::none() };
            if !pane_menu_target(app, &id) {
                return Task::none();
            }
            // Right-clicking a sibling must not activate its chat or composer.
            app.navigation_panels.close_menu();
            app.main_tabs.pane_menu = Some((id, point));
            Task::none()
        }
        Event::AppMenu(id, index, point) if launcher_visible(app, id) => {
            app.main_tabs.pane_menu = None;
            app.resource_tabs.menu = Some(Menu::App(id, index, point));
            Task::none()
        }
        Event::ShowProjects(id) if !panel_owns(app, id) && launcher_visible(app, id) => {
            if matches!(previous_menu, Some(Menu::Projects(owner)) if owner == id) {
                return Task::none();
            }
            app.resource_tabs.project_query.clear();
            app.resource_tabs.menu = Some(Menu::Projects(id));
            iced::widget::operation::focus(
                desktop_chat_input::input_panel::quick_messages::workspace_search_id(),
            )
        }
        Event::ProjectQuery(id, query)
            if launcher_visible(app, id)
                && matches!(previous_menu, Some(Menu::Projects(owner)) if owner == id) =>
        {
            app.resource_tabs.project_query = query;
            app.resource_tabs.menu = previous_menu;
            iced::widget::operation::snap_to(
                desktop_chat_input::input_panel::quick_messages::workspace_results_id(),
                iced::widget::operation::RelativeOffset::START,
            )
        }
        Event::OpenProject(id, path)
            if launcher_visible(app, id)
                && matches!(previous_menu, Some(Menu::Projects(owner)) if owner == id)
                && (app.workspace_state.recent_projects.contains(&path)
                    || app.navigation_tabs.project_path.as_ref() == Some(&path)) =>
        {
            let action = project_message(app, path);
            launch_message(app, id, action)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenBoard(id) if new_tab_active(app, id) => {
            if app.navigation_tabs.project_path.is_none() {
                let Some(path) = crate::app::message::task_board::home_project(app) else {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Info, "请先打开项目", vec![],
                    );
                };
                if let Some(tab) = find_mut(app, id) {
                    tab.board_project = Some(path);
                }
            }
            replace_launcher(app, id, Kind::App(apps::Page::TaskBoard));
            apps::activate(app)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenPage(id, key) if new_tab_active(app, id) => {
            let Some(page) = pages::lookup(key) else { return Task::none() };
            replace_launcher(app, id, Kind::App(apps::Page::Standalone(page)));
            apps::activate(app)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::SwitchPage(id, key) if active(app) == Some(id) => pages::switch(app, id, key),
        Event::Launch(id, action) if launcher_visible(app, id) => launch(app, id, action),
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
            Task::batch(scope.targets(&ids, id).iter().map(|&id| remove(app, id)))
        }
        Event::ContextMenu(id, anchor) if panel_owns(app, id) => {
            app.main_tabs.pane_menu = None;
            app.resource_tabs.menu = Some(Menu::Tab(id, anchor));
            Task::none()
        }
        Event::More if !matches!(previous_menu, Some(Menu::More)) => {
            app.resource_tabs.menu = Some(Menu::More);
            Task::none()
        }
        Event::Promote(id) if panel_owns(app, id) => promote(app, id),
        Event::AddressChanged(id, value) => {
            if let Some(search) = app.main_tabs.home_search.as_mut().filter(|s| s.id == id) {
                search.query = value;
                return ui::reset_home_results(id, search.query.is_empty());
            }
            if active(app) == Some(id)
                && let Some(Tab { kind: Kind::New(address), .. }) = find_mut(app, id)
            {
                *address = value;
            }
            Task::none()
        }
        Event::OpenAddress(id) if active(app) == Some(id) => {
            let Some(Tab { kind: Kind::New(address), .. }) = find_mut(app, id) else {
                return Task::none();
            };
            let address = address.clone();
            open_address(app, id, &address)
        }
        Event::OpenChat(id) if !panel_owns(app, id) && new_tab_active(app, id) => chat::open(app, id),
        Event::ChatWorkspaceResolved(id, user, navigation, result)
            if new_tab_active(app, id)
                && app.navigation_tabs.project_path.is_none()
                && user == app.session_state.gateway_user_generation
                && navigation == app.session_state.session_view_cache.navigation_generation =>
        {
            match result {
                Ok(path) => chat::start(app, id, path),
                Err(_) => app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "无法打开默认工作区项目",
                    vec![],
                ),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenTerminal(id) if !app.shutdown_requested && new_tab_active(app, id) => {
            let Some(project) = app.navigation_tabs.project_path.clone() else {
                if !crate::app::config::gateway_client_endpoint().is_loopback() {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "远端终端只能通过网关 PTY 打开",
                        vec![],
                    );
                }
                let user = app.session_state.gateway_user_generation;
                let navigation = app.session_state.session_view_cache.navigation_generation;
                return panel::resolve_chat_workspace().map(move |result| {
                    message(Event::TerminalWorkspaceResolved(id, user, navigation, result))
                });
            };
            open_terminal(app, id, &project)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Event::TerminalWorkspaceResolved(id, user, navigation, result)
            if !app.shutdown_requested && new_tab_active(app, id)
                && app.navigation_tabs.project_path.is_none()
                && user == app.session_state.gateway_user_generation
                && navigation == app.session_state.session_view_cache.navigation_generation
                && crate::app::config::gateway_client_endpoint().is_loopback() =>
        {
            let path = match result {
                Err(_) => {
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "无法打开默认工作区项目",
                        vec![],
                    );
                }
                Ok(path) if crate::app::project_switcher::terminal_directory_available(app, &path) => {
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
            if !panel_owns(app, id) {
                let key = tabs::work_resource_tab_id(id);
                let Some(tab) = app.navigation_tabs.open_tabs.iter_mut().find(|tab| tab.id == key)
                else {
                    return Task::none();
                };
                tab.project_path = Some(path.clone());
            }
            if let Some(tab) = find_mut(app, id) {
                tab.project = Some(path.clone());
            }
            let select = show_main_tab(app, id);
            Task::batch([select, open_terminal(app, id, &path)])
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
