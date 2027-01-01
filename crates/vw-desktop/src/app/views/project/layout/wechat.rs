use crate::app::components::input_panel;
use crate::app::{App, Message};
use iced::widget::{Space, column, container, responsive};
use iced::{Element, Length};

// Keep the pane's own header, including its session menu and status controls.
pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
) -> Element<'a, Message> {
    let theme = &app.appearance.app_theme;
    let paper = theme.palette().background;
    let line = theme.palette().text.scale_alpha(0.12);
    let transcript = container(body).width(Length::Fill).height(Length::Fill);
    let divider = container(Space::new())
        .width(Length::Fill)
        .height(1)
        .style(move |_| container::background(line));
    let editor = responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
        .height(Length::Shrink);
    container(column![transcript, divider, editor].spacing(8))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::background(paper))
        .into()
}
