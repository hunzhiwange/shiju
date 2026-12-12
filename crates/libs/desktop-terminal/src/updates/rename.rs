use crate::Shell;
use super::TerminalMessage;
type TerminalState = crate::TerminalState<Shell>;

use iced::Task;

fn start_edit(title: &str, edit_title: &mut Option<String>) {
    *edit_title = Some(title.to_string());
}

fn change_edit(edit_title: &mut Option<String>, value: String) {
    *edit_title = Some(value);
}

fn save_edit(title: &mut String, edit_title: &mut Option<String>) {
    if let Some(new) = edit_title.take() {
        let name = new.trim().to_string();
        if !name.is_empty() {
            *title = name;
        }
    }
}

fn cancel_edit(edit_title: &mut Option<String>) {
    *edit_title = None;
}

pub(super) fn update(terminal: &mut TerminalState, locale: config_ui::DesktopLocale, message: TerminalMessage) -> Task<TerminalMessage> {
    let start_id = if let TerminalMessage::RenameStart(id) = &message { Some(*id) } else { None };
    let task = update_terminal(&mut *terminal, message);
    if let Some(id) = start_id
        && let Some(tab) =
            terminal.tabs.iter_mut().find(|tab| tab.id == id && tab.default_title)
        {
            tab.edit_title = Some(
                desktop_i18n::__!(desktop_i18n::I18n::new(locale), "终端 %u", id)
                    .expect("terminal title template"),
            );
        }
    task
}

fn update_terminal(terminal: &mut TerminalState, message: TerminalMessage) -> Task<TerminalMessage> {
    match message {
        TerminalMessage::RenameStart(id) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;

            terminal.select_terminal(id);

            if let Some(tab) = terminal.tabs.iter_mut().find(|t| t.id == id) {
                start_edit(&tab.title, &mut tab.edit_title);
            }
            Task::none()
        }

        TerminalMessage::RenameChanged(id, v) => {
            if let Some(tab) = terminal.tabs.iter_mut().find(|t| t.id == id) {
                change_edit(&mut tab.edit_title, v);
            }
            Task::none()
        }

        TerminalMessage::RenameSave(id) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;

            if let Some(tab) = terminal.tabs.iter_mut().find(|t| t.id == id) {
                if tab.edit_title.as_ref().is_some_and(|title| !title.trim().is_empty()) {
                    tab.default_title = false;
                }
                save_edit(&mut tab.title, &mut tab.edit_title);
            }
            Task::none()
        }

        TerminalMessage::RenameCancel(id) => {
            terminal.tab_context_menu_id = None;
            terminal.tab_context_menu_pos = None;

            if let Some(tab) = terminal.tabs.iter_mut().find(|t| t.id == id) {
                cancel_edit(&mut tab.edit_title);
            }
            Task::none()
        }

        _ => Task::none(),
    }
}


#[cfg(test)]
#[path = "rename_tests.rs"]
mod rename_tests;
