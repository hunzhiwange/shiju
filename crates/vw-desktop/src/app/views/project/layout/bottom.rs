use crate::app::{App, Message, message, components::terminal_panel};
use desktop_workspace::views::project::layout::bottom as domain;
pub fn bottom_panel(app: &App) -> iced::Element<'_, Message> {
    let visible = crate::app::terminal::dock_visible(app);
    let drag = Message::Terminal(Box::new(message::TerminalMessage::DragStarted));
    #[cfg(not(target_arch = "wasm32"))]
    let drag = if app.terminal.is_resource_tab_visible() {
        Message::TerminalGroup(crate::app::terminal::dock_group(app), Box::new(drag))
    } else {
        drag
    };
    domain::bottom_panel(
        visible,
        app.terminal.height,
        if visible { terminal_panel::view(app) } else { iced::widget::Space::new().into() },
        drag,
    )
}
pub(super) fn fullscreen_terminal(app: &App) -> iced::Element<'_, Message> { domain::fullscreen_terminal(terminal_panel::view(app)) }
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_terminal_dock<'a>(
    app: &'a App,
    content: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    if !crate::app::terminal::dock_visible(app) {
        content
    } else if app.terminal.is_fullscreen {
        fullscreen_terminal(app)
    } else {
        iced::widget::column![content, bottom_panel(app)].height(iced::Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "bottom_tests.rs"]
mod bottom_tests;
