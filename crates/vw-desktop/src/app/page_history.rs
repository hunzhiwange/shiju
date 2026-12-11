//! Session-local history for pages in the main application shell.

use super::{
    App, Message, Screen,
    message::{ViewMessage, task_board, view},
};
use desktop_settings_shell::{SystemTab, search::SystemSettingsSearchTarget as SettingsTarget};
use iced::{Element, Task, window};

mod subpage;
use subpage::Subpage;

const HISTORY_LIMIT: usize = 100;

#[derive(Debug, Clone, Copy)]
pub enum HistoryDirection {
    Back,
    Forward,
}

#[derive(Clone, PartialEq, Eq)]
enum Page {
    Home,
    Tab(Screen, String, Subpage),
    TaskBoard(task_board::HistoryPage),
    Settings(SettingsTarget, Subpage),
}

impl Page {
    fn current(app: &App) -> Option<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        if app.startup_state != super::state::NativeStartupState::Ready {
            return None;
        }

        if app.navigation_panels.show_system_settings {
            let target = match app.navigation_panels.system_settings_tab {
                SystemTab::General => {
                    SettingsTarget::General(app.general_settings.general_settings_tab)
                }
                SystemTab::Models => SettingsTarget::Models(app.model_settings.active_tab),
                SystemTab::Agents => SettingsTarget::Agents(app.agents_settings.active_config_tab),
                SystemTab::Memory => SettingsTarget::Memory(app.memory_settings.active_tab),
                SystemTab::Autonomy => SettingsTarget::Autonomy(app.autonomy_settings.active_tab),
                SystemTab::Security => SettingsTarget::Security(app.security_settings.active_tab),
                SystemTab::Gateway => SettingsTarget::Gateway(app.gateway_settings.active_tab),
                tab => SettingsTarget::TopLevel(tab),
            };
            return Some(Self::Settings(target, Subpage::settings(app, target)));
        }

        let tabs = &app.navigation_tabs;
        if tabs.screen == Screen::Home {
            Some(Self::Home)
        } else {
            let id = tabs.active_tab_id.as_deref()?;
            if !tabs.open_tabs.iter().any(|tab| tab.id == id && tab.screen == tabs.screen) {
                return None;
            }
            if tabs.screen == Screen::TaskBoard {
                return task_board::HistoryPage::current(app).map(Self::TaskBoard);
            }
            Some(Self::Tab(tabs.screen, id.to_owned(), Subpage::current(app, tabs.screen)))
        }
    }

    fn available(&self, app: &App) -> bool {
        match self {
            Self::TaskBoard(page) => page.can_restore(app),
            Self::Tab(_, _, subpage) => self.message(app).is_some() && subpage.available(app),
            Self::Settings(_, subpage) => subpage.available(app),
            _ => self.message(app).is_some(),
        }
    }

    fn restore(&self, app: &mut App) -> Task<Message> {
        match self {
            Self::TaskBoard(page) => page.restore(app),
            Self::Settings(target, subpage) => {
                let open = if matches!(Self::current(app), Some(Self::Settings(current, _)) if current == *target)
                {
                    Task::none()
                } else {
                    view::update(app, ViewMessage::OpenSystemSettingsTarget(*target))
                };
                Task::batch([open, subpage.restore(app)])
            }
            Self::Tab(screen, id, subpage) => {
                let selected = |app: &App| {
                    app.navigation_tabs.screen == *screen
                        && app.navigation_tabs.active_tab_id.as_ref() == Some(id)
                };
                let tab = if selected(app) {
                    Task::none()
                } else {
                    self.message(app).map_or_else(Task::none, |message| view::update(app, message))
                };
                if selected(app) { Task::batch([tab, subpage.restore(app)]) } else { tab }
            }
            _ => self.message(app).map_or_else(Task::none, |message| view::update(app, message)),
        }
    }

    fn is_same_tab(&self, current: &Self) -> bool {
        match (self, current) {
            (Self::TaskBoard(target), Self::TaskBoard(current)) => target.same_project(current),
            (Self::Tab(screen, id, _), Self::Tab(current_screen, current_id, _)) => {
                screen == current_screen && id == current_id
            }
            _ => false,
        }
    }

    fn loading_from(&self, current: &Self, app: &App) -> Option<bool> {
        match (self, current) {
            (Self::TaskBoard(target), Self::TaskBoard(current))
                if target.detail_list_visible(current) =>
            {
                Some(app.task_board.task_board_loading)
            }
            (Self::Tab(_, _, target), Self::Tab(_, _, current_page))
                if self.is_same_tab(current) =>
            {
                target.loading_from(current_page, app)
            }
            _ => None,
        }
    }

    fn message(&self, app: &App) -> Option<ViewMessage> {
        Some(match self {
            Self::Home => ViewMessage::GoHome,
            Self::TaskBoard(_) => return None,
            Self::Settings(target, _) => ViewMessage::OpenSystemSettingsTarget(*target),
            Self::Tab(screen, id, _) => {
                if app
                    .navigation_tabs
                    .open_tabs
                    .iter()
                    .any(|tab| tab.id == *id && tab.screen == *screen)
                {
                    ViewMessage::TabSelected(id.clone())
                } else if let Screen::AgentManagement(page) = *screen {
                    ViewMessage::OpenAgentManagement(Some(page))
                } else if *screen == Screen::Apps {
                    // Opening a project automatically removes the Apps tab.
                    ViewMessage::OpenApps
                } else {
                    return None;
                }
            }
        })
    }
}

#[derive(Default)]
pub(crate) struct State {
    pages: Vec<Page>,
    index: usize,
    // The list can be visible while a detail page's data is being loaded.
    waiting_for_page: bool,
}

impl State {
    fn destination(&self, app: &App, direction: HistoryDirection) -> Option<usize> {
        let visit = |index: usize| {
            let page = &self.pages[index];
            self.pages.get(self.index) != Some(page) && page.available(app)
        };
        match direction {
            HistoryDirection::Back => (0..self.index).rev().find(|&index| visit(index)),
            HistoryDirection::Forward => {
                (self.index + 1..self.pages.len()).find(|&index| visit(index))
            }
        }
    }
}

pub(crate) fn initialize(app: &mut App) {
    if app.page_history.pages.is_empty() {
        record(app);
    }
}

pub(crate) fn after_update(app: &mut App) -> Option<Task<Message>> {
    if app.page_history.waiting_for_page {
        let index = app.page_history.index;
        let target = &app.page_history.pages[index];
        if let Some(current) = Page::current(app)
            && let Some(loading) = target.loading_from(&current, app)
        {
            if loading || task_board::history_navigation_blocked(app) || subpage::blocked(app) {
                return None;
            }
            let target = target.clone();
            let task = target.restore(app);
            if let Some(current) = Page::current(app) {
                if target.loading_from(&current, app) == Some(true) {
                    return Some(task);
                }
                app.page_history.pages[index] = current;
            }
            app.page_history.waiting_for_page = false;
            return Some(task);
        }
        app.page_history.waiting_for_page = false;
    }
    record(app);
    None
}

fn record(app: &mut App) {
    let Some(page) = Page::current(app) else {
        return;
    };
    let history = &mut app.page_history;
    if history.pages.get(history.index) == Some(&page) {
        return;
    }
    history.pages.truncate(history.index + 1);
    if history.pages.len() == HISTORY_LIMIT {
        history.pages.remove(0);
    }
    history.pages.push(page);
    history.index = history.pages.len() - 1;
}

pub(crate) fn can_navigate(
    app: &App,
    direction: HistoryDirection,
    window: Option<window::Id>,
) -> bool {
    window.is_none_or(|id| app.main_window_id == Some(id))
        && !app.shutdown_requested
        && !app.mobile_layout.drawer_open
        && !app.mobile_layout.mine_open
        && !app.navigation_panels.show_about_modal
        && !app.update_panel.show_cli_install_modal
        && app.app_providers.leave.pending.is_none()
        && app.session_state.question_modal_request.is_none()
        && app.session_state.permission_modal_request.is_none()
        && app.workspace_state.new_session_picker_project.is_none()
        && app.session_state.chat_fork_dialog.is_none()
        && app.session_state.session_rename_id.is_none()
        && app.main_tabs.rename.is_none()
        && !crate::app::views::apps::bookmark_modal_open(app)
        && !app.cron_settings.add_draft.submitting
        && !app.cron_settings.edit_draft.submitting
        && (!app.navigation_panels.show_system_settings
            || app.navigation_panels.system_settings_help_tab.is_none())
        && !app.search.show_search_overlay
        && !task_board::history_navigation_blocked(app)
        && !subpage::blocked(app)
        && app.page_history.destination(app, direction).is_some()
}

pub(crate) fn navigate(app: &mut App, direction: HistoryDirection) -> Task<Message> {
    let Some(index) = app.page_history.destination(app, direction) else {
        return Task::none();
    };
    app.page_history.waiting_for_page = false;
    let destination = app.page_history.pages[index].clone();
    app.navigation_panels.close_menu();
    let close_detail =
        if matches!(Page::current(app), Some(Page::Settings(_, Subpage::Models(Some(_)))))
            && !matches!(destination, Page::Settings(_, Subpage::Models(_)))
        {
            Subpage::Models(None).restore(app)
        } else {
            Task::none()
        };
    let leaving_settings =
        app.navigation_panels.show_system_settings && !matches!(destination, Page::Settings(..));
    let close_settings = if leaving_settings {
        view::update(app, ViewMessage::ToggleSystemSettings)
    } else {
        Task::none()
    };
    let select_page = if Page::current(app).as_ref() == Some(&destination) {
        Task::none()
    } else {
        destination.restore(app)
    };
    if let Some(current) = Page::current(app) {
        if current == destination {
            app.page_history.index = index;
        } else if destination.is_same_tab(&current) {
            app.page_history.index = index;
            app.page_history.waiting_for_page =
                destination.loading_from(&current, app) == Some(true);
            if !app.page_history.waiting_for_page {
                app.page_history.pages[index] = current;
            }
        }
    }
    Task::batch([close_detail, close_settings, select_page])
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn shortcut(
    event: &iced::Event,
    status: iced::event::Status,
) -> Option<HistoryDirection> {
    use iced::{event, keyboard};

    if status != event::Status::Ignored {
        return None;
    }
    let iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Character(key),
        modifiers,
        repeat: false,
        ..
    }) = event
    else {
        return None;
    };
    if *modifiers != keyboard::Modifiers::COMMAND {
        return None;
    }
    match key.as_str() {
        "[" => Some(HistoryDirection::Back),
        "]" => Some(HistoryDirection::Forward),
        _ => None,
    }
}

pub(crate) fn controls(app: &App) -> Element<'static, Message> {
    use desktop_assets::assets::Icon;
    use iced::widget::row;

    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let (back, forward) =
        if cfg!(target_os = "macos") { ("⌘[", "⌘]") } else { ("Ctrl+[", "Ctrl+]") };
    row![
        history_button(app, HistoryDirection::Back, Icon::ChevronLeft, i18n.__("返回"), back),
        history_button(
            app,
            HistoryDirection::Forward,
            Icon::ChevronRight,
            i18n.__("前进"),
            forward
        ),
    ]
    .spacing(4)
    .into()
}

fn history_button(
    app: &App,
    direction: HistoryDirection,
    icon: desktop_assets::assets::Icon,
    label: &str,
    shortcut: &'static str,
) -> Element<'static, Message> {
    use desktop_navigation::components::top_bar::widgets;
    use iced::widget::{button, container, row, svg, text, tooltip};

    let enabled = can_navigate(app, direction, None);
    let icon_alpha = if enabled { 1.0 } else { 0.22 };
    let icon = widgets::icon_svg(icon).style(move |theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(icon_alpha)),
    });
    let control = button(container(icon).center(24))
        .padding(0)
        .style(move |theme, status| {
            let mut style = widgets::icon_toggle_button_style(theme, status, enabled, false);
            style.border.radius = 12.0.into();
            style
        })
        .on_press_maybe(
            enabled.then_some(Message::View(ViewMessage::NavigateHistory(direction, None))),
        );
    let shortcut =
        container(text(shortcut).size(12)).padding([2, 6]).style(|theme: &iced::Theme| {
            container::Style {
                background: Some(theme.palette().text.scale_alpha(0.14).into()),
                border: iced::border::rounded(8),
                ..Default::default()
            }
        });
    let hint =
        container(row![text(label.to_owned()).size(13), shortcut].spacing(8).align_y(iced::Center))
            .padding([4, 8])
            .style(|theme| {
                let mut style = widgets::icon_tooltip_style(theme);
                style.border.radius = 14.0.into();
                style
            });
    tooltip(control, hint, tooltip::Position::Bottom).gap(4).into()
}

#[cfg(test)]
#[path = "page_history_tests.rs"]
mod tests;
