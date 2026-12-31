use iced::widget::{Row, Space, container, row};
use iced::{Alignment, Element, Length};

use desktop_assets::assets::Icon;

pub const ROW_PADDING: [u16; 2] = [2, 5];
pub const INDENT: f32 = 20.0;
const ICON_SLOT: f32 = 16.0;
const NAME_GAP: f32 = 4.0;

pub fn folder_icon(expanded: bool) -> Icon {
    if expanded { Icon::FolderOpen } else { Icon::FolderClosed }
}

pub fn content<'a, Message: 'a>(
    depth: usize,
    icon: impl Into<Element<'a, Message>>,
    name: impl Into<Element<'a, Message>>,
) -> Row<'a, Message> {
    row![
        Space::new().width(Length::Fixed(depth as f32 * INDENT)),
        row![container(icon).width(Length::Fixed(ICON_SLOT)), name.into()]
            .spacing(NAME_GAP)
            .align_y(Alignment::Center)
            .width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill)
}

pub(crate) fn row_chrome(depth: usize) -> f32 {
    2.0 * f32::from(ROW_PADDING[1]) + depth as f32 * INDENT + ICON_SLOT + NAME_GAP
}

pub(crate) fn estimate_editor_width(depth: usize) -> f32 {
    row_chrome(depth) + 100.0
}

pub(crate) fn estimate_name_width(depth: usize, name: &str, project: bool) -> f32 {
    let text_width = name.chars().map(|ch| if ch.is_ascii() { 8.0 } else { 13.5 }).sum::<f32>()
        * if project { 1.06 } else { 1.0 };
    let chevron = if project { ICON_SLOT + NAME_GAP } else { 0.0 };
    row_chrome(depth) + text_width + chevron
}
