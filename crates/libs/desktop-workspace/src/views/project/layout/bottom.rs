use iced::widget::{Space, column, container, mouse_area};
use iced::{Element, Length};




use super::super::handles::VResizeHandle;
use super::super::badge_styles::panel_style_no_border;

pub fn bottom_panel<'a, Message: Clone + 'static>(visible: bool, height: f32, content: Element<'a, Message>, drag_started: Message) -> Element<'a, Message> {
    if visible {
        let terminal_h = height.max(0.0);

        let handle_h = VResizeHandle::HIT_HEIGHT;
        let content_h = terminal_content_height(terminal_h, handle_h);

        let vdivider = mouse_area(VResizeHandle)
            .on_press(drag_started);

        let terminal_content = container(content)
            .width(Length::Fill)
            .height(Length::Fixed(content_h))
            .style(panel_style_no_border)
            .padding(0);

        let terminal = column![
            container(vdivider).width(Length::Fill).height(Length::Fixed(handle_h)),
            terminal_content
        ]
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill);

        column![terminal].width(Length::Fill).height(Length::Fixed(terminal_h)).into()
    } else {
        container(Space::new()).width(Length::Fill).into()
    }
}

pub fn fullscreen_terminal<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(panel_style_no_border)
        .into()
}

fn terminal_content_height(terminal_h: f32, handle_h: f32) -> f32 {
    (terminal_h.max(0.0) - handle_h.max(0.0)).max(0.0)
}



#[cfg(test)]
#[path = "bottom_tests.rs"]
mod bottom_tests;
