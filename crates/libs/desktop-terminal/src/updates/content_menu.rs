use crate::Shell;
use super::{TerminalMessage, Effect};
type TerminalState = crate::TerminalState<Shell>;
use iced::Task;
use desktop_i18n::I18n;



pub use crate::message::ContentAction;

pub(super) fn update(
    terminal: &mut TerminalState,
    theme: &iced::Theme,
    project_path: Option<&str>,
    locale: config_ui::DesktopLocale,
    focused: &mut bool,
    effects: &mut Vec<Effect>,
    message: TerminalMessage,
) -> Task<TerminalMessage> {
    match message {
        TerminalMessage::ContentMenuOpen(id, position) => {
            if terminal.activate_visible_tab(id) {
                terminal.panes.split_menu = None;
                terminal.tab_context_menu_id = None;
                terminal.tab_context_menu_pos = None;
                terminal.content_menu = Some((id, position));
                terminal.content_menu_link = terminal
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .and_then(|tab| crate::terminal_panel::terminal_link_at(&tab.term, id, position));
                return super::event::focus_active_terminal(terminal, focused, effects);
            }
            Task::none()
        }
        TerminalMessage::ContentMenuClose => {
            terminal.content_menu = None;
            terminal.content_menu_link = None;
            Task::none()
        }
        TerminalMessage::ContentMenuAction(id, action) => {
            if !terminal.content_menu.is_some_and(|(menu_id, _)| menu_id == id) {
                return Task::none();
            }
            terminal.content_menu = None;
            let link = terminal.content_menu_link.take();
            run_action(terminal, theme, project_path, locale, focused, effects, id, action, link)
        }
        TerminalMessage::ClipboardShortcut(
            widget_id,
            action @ (ContentAction::Copy | ContentAction::PasteText),
        ) => {
            let Some(id) = terminal.tabs.iter().find(|tab| {
                terminal.active_id == Some(tab.id)
                    && terminal.panes.is_visible_tab(tab.id)
                    && tab.term.widget_id() == &widget_id
                    && tab.edit_title.is_none()
            }).map(|tab| tab.id) else { return Task::none() };
            run_action(terminal, theme, project_path, locale, focused, effects, id, action, None)
        }
        TerminalMessage::ClipboardShortcut(..) => Task::none(),
        TerminalMessage::PasteDroppedPaths(id, paths) => {
            if !terminal.is_displayed() || !terminal.panes.is_visible_tab(id) {
                return Task::none();
            }
            let Some(tab) = terminal.tabs.iter_mut().find(|tab| tab.id == id && tab.edit_title.is_none())
            else {
                return Task::none();
            };
            let shell = Shell::resolve(tab.shell_program).map_or(terminal.shell, |(shell, _)| shell);
            let text = shell.format_paste_paths(&paths);
            if text.is_empty() {
                return Task::none();
            }
            tab.term.handle(iced_term::Command::ProxyToBackend(
                iced_term::BackendCommand::Paste(text),
            ));
            terminal.activate_visible_tab(id);
            super::event::focus_active_terminal(terminal, focused, effects)
        }
        TerminalMessage::PasteResolved(widget_id, text) => {
            if let Some(text) = text.filter(|text| !text.is_empty())
                && terminal.is_displayed()
                && let Some(tab) = terminal.tabs.iter_mut().find(|tab| {
                    terminal.active_id == Some(tab.id)
                        && terminal.panes.is_visible_tab(tab.id)
                        && tab.term.widget_id() == &widget_id
                        && tab.edit_title.is_none()
                })
            {
                tab.term.handle(iced_term::Command::ProxyToBackend(
                    iced_term::BackendCommand::Paste(text),
                ));
            }
            Task::none()
        }
        _ => unreachable!("unexpected terminal content menu message"),
    }
}

fn run_action(terminal: &mut TerminalState, theme: &iced::Theme, project_path: Option<&str>, locale: config_ui::DesktopLocale, focused: &mut bool, effects: &mut Vec<Effect>, id: u64, action: ContentAction, link: Option<iced_term::ResolvedLink>) -> Task<TerminalMessage> {
    if !terminal.is_displayed() || terminal.active_id != Some(id) {
        return Task::none();
    }
    let Some(tab) = terminal.tabs.iter_mut().find(|tab| tab.id == id) else {
        return Task::none();
    };
    let directory = || {
        tab.term
            .working_directory()
            .filter(|dir| !dir.as_os_str().is_empty())
            .or_else(|| project_path.map(std::path::PathBuf::from))
    };

    match action {
        ContentAction::OpenLink => {
            match link {
                Some(iced_term::ResolvedLink::Path(path)) => {
                    effects.push(Effect::OpenPath { path, directory: directory() });
                }
                Some(iced_term::ResolvedLink::Url(url)) => {
                    effects.push(Effect::OpenUrl(url));
                }
                None => {}
            }
            Task::none()
        }
        ContentAction::RevealInFinder => {
            if let Some(iced_term::ResolvedLink::Path(path)) = link {
                effects.push(Effect::RevealPath { path, directory: directory() });
            }
            Task::none()
        }
        ContentAction::OpenWithDefaultApp => {
            if let Some(iced_term::ResolvedLink::Path(path)) = link {
                effects.push(Effect::OpenPathDefaultApp { path, directory: directory() });
            }
            Task::none()
        }
        ContentAction::CopyLink => match link {
            Some(iced_term::ResolvedLink::Path(path)) => {
                effects.push(Effect::CopyPath { path, directory: directory() });
                Task::none()
            }
            Some(iced_term::ResolvedLink::Url(url)) => iced::clipboard::write(url),
            None => Task::none(),
        },
        ContentAction::NewTerminal => super::tabs::update(terminal, theme, project_path, focused, effects, TerminalMessage::Add),
        ContentAction::Split(direction) => {
            let panes = &terminal.panes;
            let message = TerminalMessage::Split(panes.instance.clone(), panes.focused, direction);
            super::panes::update(terminal, theme, project_path, focused, effects, message)
        }
        ContentAction::AddNote(target) => {
            target.submit(tab.term.selected_text());
            Task::none()
        }
        ContentAction::Copy => {
            let text = tab.term.selected_text();
            if text.is_empty() { Task::none() } else { iced::clipboard::write(text) }
        }
        ContentAction::Paste | ContentAction::PasteText => {
            let widget_id = tab.term.widget_id().clone();
            let resolve = move |text| {
                TerminalMessage::PasteResolved(widget_id.clone(), text)
            };
            if matches!(action, ContentAction::PasteText) {
                return iced::clipboard::read().map(resolve);
            }
            Task::future(async { clipboard_file_paths() }).then(move |paths| {
                let resolve = resolve.clone();
                match paths {
                    Some(text) => Task::done(resolve(Some(text))),
                    None => iced::clipboard::read().map(resolve),
                }
            })
        }
        ContentAction::SelectAll | ContentAction::Clear => {
            let command = match action {
                ContentAction::SelectAll => iced_term::BackendCommand::SelectAll,
                _ => iced_term::BackendCommand::Clear,
            };
            tab.term.handle(iced_term::Command::ProxyToBackend(command));
            Task::none()
        }
        ContentAction::AskInChat | ContentAction::InsertInChat => {
            let selection = tab.term.selected_text();
            let text = if matches!(action, ContentAction::AskInChat) {
                let prompt = I18n::new(locale).__("请帮我排查这个终端问题。");
                if selection.is_empty() {
                    prompt.to_string()
                } else {
                    format!("{prompt}\n{selection}")
                }
            } else {
                selection
            };
            if text.is_empty() {
                return Task::none();
            }
            *focused = false;
            effects.push(Effect::AppendChat(text));
            Task::none()
        }
        ContentAction::CloseTab => {
            super::tabs::close_tab(terminal, focused, effects, id, Some((theme, project_path)))
        }
    }
}

fn clipboard_file_paths() -> Option<String> {
    let paths = arboard::Clipboard::new().ok()?.get().file_list().ok()?;
    if paths.is_empty() {
        return None;
    }
    Some(Shell::Sh.format_paste_paths(&paths))
}
