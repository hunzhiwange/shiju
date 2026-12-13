use super::styles::rounded_action_btn_style;
use desktop_assets::assets::Icon;
use iced::alignment::Vertical;
use iced::widget::{Button, Row, button, container, row, text};
use iced::{Alignment, Border, Element, Length, Padding, Pixels, Theme};

const TAB_TEXT_SIZE: Pixels = Pixels(15.0);

pub fn settings_tab_style(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let palette = theme.extended_palette();
    style.border = Border { radius: 10.0.into(), ..Default::default() };
    style.background = if active || matches!(status, button::Status::Pressed) {
        Some(palette.background.strong.color.scale_alpha(0.5).into())
    } else if matches!(status, button::Status::Hovered) {
        Some(palette.background.weak.color.into())
    } else {
        None
    };
    style.text_color = if active { theme.palette().text } else { palette.background.strong.text };
    style
}

pub fn settings_tab_button<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    on_press: Option<Message>,
) -> Button<'a, Message> {
    let label = text(label).size(TAB_TEXT_SIZE).align_y(Vertical::Center);
    tab_button(label, selected, on_press, [8, 14].into())
}

pub fn settings_tab_button_with_trailing<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    trailing: Element<'a, Message>,
    selected: bool,
    on_press: Message,
) -> Button<'a, Message> {
    let label = text(label).size(TAB_TEXT_SIZE).align_y(Vertical::Center);
    let line_height = text::LineHeight::default().to_absolute(TAB_TEXT_SIZE);
    let trailing = container(trailing).max_height(line_height);
    let content = row![label, trailing].spacing(4).align_y(Alignment::Center);
    tab_button(content, selected, Some(on_press), [8, 14].into())
}

pub fn settings_tab_button_with_active_help<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    on_press: Message,
    help: impl FnOnce() -> Element<'a, Message>,
) -> Button<'a, Message> {
    if selected {
        settings_tab_button_with_trailing(label, help(), true, on_press)
    } else {
        settings_tab_button(label, false, Some(on_press))
    }
}

pub fn settings_tab_help_button<Message: Clone + 'static>(
    on_press: Message,
) -> Element<'static, Message> {
    use super::icons::{icon_btn_style, icon_btn_svg_style, icon_svg};

    button(icon_svg(Icon::QuestionCircle, 14.0).style(icon_btn_svg_style))
        .padding([4, 6])
        .style(icon_btn_style)
        .on_press(on_press)
        .into()
}

pub fn settings_compact_tab_button<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    on_press: Message,
) -> Button<'a, Message> {
    let label = text(label).size(12).align_y(Vertical::Center);
    tab_button(label, selected, Some(on_press), [7, 12].into())
}

fn tab_button<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    selected: bool,
    on_press: Option<Message>,
    mut padding: Padding,
) -> Button<'a, Message> {
    if cfg!(target_os = "macos") {
        padding.top -= 0.5;
        padding.bottom += 0.5;
    }

    button(content)
        .padding(padding)
        .style(move |theme, status| settings_tab_style(theme, status, selected))
        .on_press_maybe(on_press)
}

pub fn settings_tab_row<'a, Message>(
    tabs: impl IntoIterator<Item = Element<'a, Message>>,
) -> Row<'a, Message> {
    row(tabs).spacing(8).align_y(Alignment::Center)
}

pub fn sidebar_action<'a, Message: Clone + 'a>(
    icon: Element<'a, Message>,
    label: impl Into<String>,
    trailing: Option<String>,
    active: bool,
    event: Message,
) -> Element<'a, Message> {
    let label: String = label.into();
    let mut content = row![
        container(icon).center_x(20),
        container(text(label).size(13).wrapping(text::Wrapping::None))
            .width(Length::Fill)
            .clip(true),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(trailing) = trailing {
        content = content.push(
            text(trailing).size(12).wrapping(text::Wrapping::None).style(text::secondary),
        );
    }
    sidebar_button(container(content).center_y(Length::Fill), active, event).padding([0, 8]).into()
}

pub fn sidebar_button<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    active: bool,
    event: Message,
) -> iced::widget::Button<'a, Message> {
    button(content)
        .width(Length::Fill)
        .height(30)
        .style(move |theme, status| {
            let ink = theme.palette().text;
            let mut style = rounded_action_btn_style(theme, status);
            style.border = iced::border::rounded(7);
            style.background = match status {
                button::Status::Pressed => Some(ink.scale_alpha(0.11).into()),
                button::Status::Hovered if active => Some(ink.scale_alpha(0.09).into()),
                _ if active => Some(ink.scale_alpha(0.07).into()),
                button::Status::Hovered => Some(ink.scale_alpha(0.045).into()),
                _ => None,
            };
            style
        })
        .on_press(event)
}
