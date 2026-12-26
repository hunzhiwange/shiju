use crate::Shell;
use super::{TerminalMessage, Effect};
type TerminalState = crate::TerminalState<Shell>;

use iced::Task;

pub(super) fn close_tab(
    terminal: &mut TerminalState,
    focused: &mut bool,
    effects: &mut Vec<Effect>,
    id: u64,
    replacement: Option<(&iced::Theme, Option<&str>)>,
) -> Task<TerminalMessage> {
    close_tabs(terminal, focused, effects, &[id], replacement)
}

fn close_tabs(
    terminal: &mut TerminalState,
    focused: &mut bool,
    _effects: &mut Vec<Effect>,
    ids: &[u64],
    _replacement: Option<(&iced::Theme, Option<&str>)>,
) -> Task<TerminalMessage> {
    #[cfg(not(target_arch = "wasm32"))]
    let was_active = terminal.active_id.is_some_and(|id| ids.contains(&id));
    #[cfg(not(target_arch = "wasm32"))]
    let fullscreen = terminal.is_fullscreen;
    let mut changed = false;
    for &id in ids {
        changed |= terminal.close_terminal(id);
    }
    if !changed {
        return Task::none();
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((theme, project_path)) = _replacement
        && was_active
        && terminal.is_displayed()
        && terminal.ensure_default_terminal(project_path.map(std::path::PathBuf::from))
    {
        terminal.set_fullscreen(fullscreen);
        terminal.apply_app_theme(theme);
    }
    if terminal.tabs.is_empty() {
        if !terminal.is_standalone() && !terminal.is_resource_tab_visible() {
            terminal.set_visible(false);
        }
        if *focused {
            *focused = false;
        }
    }
    let reap = reap_retired_task(terminal);
    #[cfg(not(target_arch = "wasm32"))]
    if was_active && *focused {
        return Task::batch([reap, super::event::focus_active_terminal(terminal, focused, _effects)]);
    }
    reap
}

pub fn reap_retired_task(terminal: &TerminalState) -> Task<TerminalMessage> {
    if terminal.has_retired() {
        Task::done(TerminalMessage::ReapRetired)
    } else {
        Task::none()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn add_to_pane(
    terminal: &mut TerminalState,
    theme: &iced::Theme,
    project_path: Option<&str>,
    focused: &mut bool,
    effects: &mut Vec<Effect>,
    pane: iced::widget::pane_grid::Pane,
) -> Task<TerminalMessage> {
    if terminal.panes.grid.get(pane).is_none() {
        return Task::none();
    }
    terminal.tab_context_menu_id = None;
    terminal.tab_context_menu_pos = None;
    terminal.content_menu = None;
    terminal.content_menu_link = None;
    terminal.panes.split_menu = None;
    if terminal
        .add_terminal_to_pane(pane, project_path.map(std::path::PathBuf::from))
    {
        terminal.apply_app_theme(theme);
        return super::event::focus_active_terminal(terminal, focused, effects);
    }
    effects.push(Effect::LocalizedError { source: "无法启动终端", arguments: vec![] });
    Task::none()
}

pub(super) fn update(
    terminal: &mut TerminalState,
    theme: &iced::Theme,
    project_path: Option<&str>,
    focused: &mut bool,
    effects: &mut Vec<Effect>,
    message: TerminalMessage,
) -> Task<TerminalMessage> {
    #[cfg(target_arch = "wasm32")]
    let _ = (theme, project_path, &effects);
    match message {
        #[cfg(not(target_arch = "wasm32"))]
        TerminalMessage::Add => {
            let pane = terminal.panes.focused;
            add_to_pane(terminal, theme, project_path, focused, effects, pane)
        },
        #[cfg(target_arch = "wasm32")]
        TerminalMessage::Add => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        TerminalMessage::Duplicate(id) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            terminal.content_menu = None;
            terminal.content_menu_link = None;
            terminal.panes.split_menu = None;
            if terminal.duplicate_terminal(id, project_path.map(std::path::PathBuf::from)) {
                terminal.apply_app_theme(theme);
                return super::event::focus_active_terminal(terminal, focused, effects);
            }
            Task::none()
        }
        #[cfg(target_arch = "wasm32")]
        TerminalMessage::Duplicate(_) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            Task::none()
        }
        TerminalMessage::Select(id) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            if !terminal.select_terminal(id) {
                return Task::none();
            }
            *focused = true;
            #[cfg(not(target_arch = "wasm32"))]
            terminal.apply_app_theme(theme);
            #[cfg(not(target_arch = "wasm32"))]
            return super::event::focus_active_terminal(terminal, focused, effects);
            #[cfg(target_arch = "wasm32")]
            Task::none()
        }
        TerminalMessage::Close(id) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            if terminal.tabs.len() <= 1 {
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            let replacement = Some((theme, project_path));
            #[cfg(target_arch = "wasm32")]
            let replacement = None;
            close_tab(terminal, focused, effects, id, replacement)
        }
        TerminalMessage::CloseTabs(id, scope) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            #[cfg(not(target_arch = "wasm32"))]
            let ids = scope.targets(terminal.panes.tabs_containing(id), id).to_vec();
            #[cfg(target_arch = "wasm32")]
            let ids = {
                let tabs: Vec<_> = terminal.tabs.iter().map(|tab| tab.id).collect();
                scope.targets(&tabs, id).to_vec()
            };
            close_tabs(terminal, focused, effects, &ids, Some((theme, project_path)))
        }
        TerminalMessage::ReapRetired => {
            terminal.reap_retired();
            Task::none()
        }
        TerminalMessage::TabContextOpen(id, x, y) => {
            if !terminal.select_terminal(id) {
                return Task::none();
            }
            *focused = true;
            #[cfg(not(target_arch = "wasm32"))]
            {
                terminal.group_menu = None;
                terminal.apply_app_theme(theme);
            }
            terminal.tab_context_menu_id = Some(id);
            terminal.tab_context_menu_pos = Some((x, y));
            #[cfg(not(target_arch = "wasm32"))]
            return super::event::focus_active_terminal(terminal, focused, effects);
            #[cfg(target_arch = "wasm32")]
            Task::none()
        }
        TerminalMessage::TabContextClose => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;
            Task::none()
        }
        _ => Task::none(),
    }
}


#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tabs_tests;
