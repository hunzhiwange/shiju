use crate::Shell;
use super::{TerminalMessage, Effect};
type TerminalState = crate::TerminalState<Shell>;

use iced::Task;

#[cfg(not(target_arch = "wasm32"))]
pub fn focus_active_terminal(terminal: &mut TerminalState, focused: &mut bool, effects: &mut Vec<Effect>) -> Task<TerminalMessage> {
    let Some(tab) = terminal.tabs.iter().find(|tab| {
        Some(tab.id) == terminal.active_id
            && terminal.is_displayed()
            && tab.edit_title.is_none()
    }) else {
        return Task::none();
    };
    let widget_id = tab.term.widget_id().clone();
    *focused = true;
    effects.push(Effect::Focus);
    iced_term::TerminalView::focus(widget_id)
}

fn apply_drag_started(terminal: &mut TerminalState, cursor_y: f32) {
    terminal.is_dragging = true;
    terminal.drag_anchor_y = Some(cursor_y);
    terminal.drag_start_height = terminal.height;
}

pub(super) fn update(
    terminal: &mut TerminalState,
    cursor_y: f32,
    focused: &mut bool,
    effects: &mut Vec<Effect>,
    message: TerminalMessage,
) -> Task<TerminalMessage> {
    #[cfg(target_arch = "wasm32")]
    let _ = (&focused, &effects);
    match message {
        #[cfg(not(target_arch = "wasm32"))]
        TerminalMessage::Event(iced_term::Event::BackendCall(id, cmd)) => {
            let clicked = matches!(cmd, iced_term::BackendCommand::SelectStart(..))
                || matches!(
                    cmd,
                    iced_term::BackendCommand::MouseReport(
                        iced_term::MouseButton::LeftButton
                            | iced_term::MouseButton::MiddleButton
                            | iced_term::MouseButton::RightButton,
                        _,
                        _,
                        true
                    )
                );
            let terminal = &mut *terminal;
            if matches!(
                cmd,
                iced_term::BackendCommand::Write(_)
                    | iced_term::BackendCommand::Paste(_)
                    | iced_term::BackendCommand::ProcessLink(iced_term::LinkAction::Open, _)
            ) && (!terminal.is_displayed()
                || terminal.active_id != Some(id)
                || terminal.tabs.iter().any(|tab| tab.id == id && tab.edit_title.is_some()))
            {
                return Task::none();
            }
            let focus = if clicked && terminal.activate_visible_tab(id) {
                focus_active_terminal(terminal, focused, effects)
            } else {
                Task::none()
            };

            if let Some(tab) = terminal.tabs.iter_mut().find(|t| t.id == id) {
                use iced_term::actions::Action;
                match tab.term.handle(iced_term::Command::ProxyToBackend(cmd)) {
                    Action::Shutdown => return super::tabs::close_tab(terminal, focused, effects, id, None),
                    Action::OpenPath(path) => effects.push(Effect::OpenPath {
                        path,
                        directory: tab.term.working_directory(),
                    }),
                    _ => {}
                }
            }
            focus
        }

        #[cfg(target_arch = "wasm32")]
        TerminalMessage::Event(_) => Task::none(),

        #[cfg(not(target_arch = "wasm32"))]
        TerminalMessage::ToggleFullscreen
            if terminal.is_visible && !terminal.is_standalone() =>
        {
            terminal.set_fullscreen(!terminal.is_fullscreen);
            focus_active_terminal(terminal, focused, effects)
        }
        TerminalMessage::DragStarted
            if terminal.is_visible && !terminal.is_fullscreen && !terminal.is_standalone() =>
        {
            apply_drag_started(&mut *terminal, cursor_y);

            Task::none()
        }

        _ => Task::none(),
    }
}


#[cfg(test)]
#[path = "event_tests.rs"]
mod event_tests;
