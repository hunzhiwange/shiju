use crate::app::Message;
use crate::app::components::top_bar::dancer;
use iced::{
    ContentFit, Element, Length, Size,
    widget::{Space, container, image, row},
};

pub(super) fn frame<'a>(
    chat: Element<'a, Message>,
    size: Size,
    timing: (usize, usize),
    sheets: &[image::Handle; 2],
) -> Element<'a, Message> {
    // Keep the editor at child index 1 as the side margins collapse.
    let available = ((size.width - 560.0) / 2.0).min(128.0);
    let width = if available >= 96.0 && size.height >= 360.0 { available } else { 0.0 };
    let wing = |right: bool| -> Element<'a, Message> {
        if width == 0.0 {
            return Space::new().width(0).into();
        }
        let h = (size.height * 0.22).min(width * 0.95).min(154.0);
        let sprite = dancer(sheets, right, timing)
            .width(h * 160.0 / 208.0)
            .height(h)
            .content_fit(ContentFit::Contain);
        container(sprite)
            .width(width)
            .height(Length::Fill)
            .align_x(if right { iced::Left } else { iced::Right })
            .align_y(iced::Bottom)
            .into()
    };
    row![wing(false), chat, wing(true)].height(Length::Fill).into()
}
