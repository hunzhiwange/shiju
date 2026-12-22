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

fn row_chrome(depth: usize) -> f32 {
    2.0 * f32::from(ROW_PADDING[1]) + depth as f32 * INDENT + ICON_SLOT + NAME_GAP
}

pub(super) fn include_editor(width: &mut f32, depth: usize) {
    *width = width.max(row_chrome(depth) + 100.0);
}

pub(super) fn include_name(width: &mut f32, depth: usize, name: &str, project: bool) {
    use iced::advanced::text::{Paragraph as _, Shaping, Wrapping};
    let mut font = iced::Font::DEFAULT;
    if project {
        font.weight = iced::font::Weight::Semibold;
    }
    let label = iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::text::Text {
        content: name,
        bounds: iced::Size::INFINITE,
        size: 13.0.into(),
        line_height: Default::default(),
        font,
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: if project { Shaping::Advanced } else { Shaping::default() },
        wrapping: Wrapping::None,
    });
    let chevron = if project { ICON_SLOT + NAME_GAP } else { 0.0 };
    *width = width.max(row_chrome(depth) + label.min_width() + chevron);
}
