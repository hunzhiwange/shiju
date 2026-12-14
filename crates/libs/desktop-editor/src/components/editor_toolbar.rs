use desktop_assets::assets::{self, Icon};
use iced::widget::svg::Svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{button, container, row, text};
use iced::{Background, Border, Color, Element, Length};

pub fn icon_svg(icon: Icon) -> Svg<'static> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(16.0)).height(Length::Fixed(16.0))
}

pub(crate) fn icon_button_style(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
    is_highlighted: bool,
) -> iced::widget::button::Style {
    let p = theme.palette().primary;
    let highlight_bg = Color::from_rgba(p.r, p.g, p.b, 0.12);
    let highlight_hover_bg = Color::from_rgba(p.r, p.g, p.b, 0.18);
    let bg = if is_highlighted {
        match status {
            iced::widget::button::Status::Hovered => highlight_hover_bg,
            iced::widget::button::Status::Pressed => highlight_hover_bg,
            _ => highlight_bg,
        }
    } else {
        match status {
            iced::widget::button::Status::Hovered => Color::from_rgba8(242, 242, 242, 1.0),
            iced::widget::button::Status::Pressed => Color::from_rgba8(236, 236, 236, 1.0),
            _ => Color::from_rgba8(250, 250, 250, 1.0),
        }
    };
    let border_color = if is_highlighted { p } else { Color::from_rgba8(225, 225, 225, 1.0) };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        border: Border { width: 1.0, color: border_color, radius: 8.0.into() },
        ..Default::default()
    }
}

pub(crate) fn tooltip_content_style() -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color: None,
        background: Some(Background::Color(Color::from_rgba8(245, 245, 245, 1.0))),
        border: Border {
            width: 1.0,
            color: Color::from_rgba8(210, 210, 210, 1.0),
            radius: 8.0.into(),
        },
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

pub fn icon_button<'a, Message: Clone + 'static>(
    icon: Icon,
    tip: &'a str,
    position: TooltipPosition,
    on: Message,
    is_highlighted: bool,
) -> Element<'a, Message> {
    let btn = button(icon_svg(icon))
        .on_press(on)
        .padding(6)
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .style(move |theme, status| icon_button_style(theme, status, is_highlighted));

    let tip_content =
        container(text(tip.to_string())).padding([6, 10]).style(|_theme| tooltip_content_style());

    Tooltip::new(btn, tip_content, position).gap(10).into()
}

pub fn view<'a, Message: Clone + 'static>(
    is_project: bool,
    i18n: desktop_i18n::I18n,
    on_save: Option<Message>,
    is_dirty: bool,
    on_undo: Message,
    on_redo: Message,
) -> Element<'a, Message> {
    if is_project {
        return row![].spacing(6).into();
    }

    let mut tools = row![].spacing(6);

    if let Some(save_msg) = on_save {
        let save_btn = icon_button(
            Icon::Save,
            if is_dirty {
                i18n.__("保存文件 (已修改)")
            } else {
                i18n.__("保存文件")
            },
            TooltipPosition::Bottom,
            save_msg,
            is_dirty,
        );
        tools = tools.push(save_btn);
    }

    let undo_btn = icon_button(
        Icon::ArrowCounterClockwise,
        i18n.__("撤销"),
        TooltipPosition::Bottom,
        on_undo,
        false,
    );

    let redo_btn = icon_button(
        Icon::ArrowClockwise,
        i18n.__("重做"),
        TooltipPosition::Bottom,
        on_redo,
        false,
    );

    tools = tools.push(undo_btn).push(redo_btn);

    tools.into()
}
