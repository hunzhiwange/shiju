use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style as settings_rounded_button_style, settings_panel_style,
    settings_text_input_style as settings_input_style,
};
use iced::widget::svg::Svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{button, column, container, row, text};
use iced::{Background, Border, Color, Element, Length, Theme};

pub fn icon_svg(icon: Icon, size: f32) -> Svg<'static> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(size)).height(Length::Fixed(size))
}

pub fn tooltip_bubble_el<'a, Message: 'a>(
    content: Element<'a, Message>,
) -> iced::widget::Container<'a, Message> {
    container(content).padding([6, 8]).style(|_theme: &Theme| iced::widget::container::Style {
        background: Some(Color::from_rgba8(24, 24, 24, 0.96).into()),
        text_color: Some(Color::WHITE),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 8.0.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.40),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        snap: false,
    })
}

pub fn tooltip_bubble<'a, Message: 'a>(tip: &'a str) -> iced::widget::Container<'a, Message> {
    tooltip_bubble_el(text(tip).size(12).into())
}

pub fn action_icon(label: &str) -> Icon {
    match label {
        "打开" => Icon::ChevronRight,
        "打开最近" => Icon::ArrowClockwise,
        "打开文件夹" => Icon::FolderOpen,
        "项目管理" => Icon::Gear,
        "添加" => Icon::Plus,
        "独立窗口" => Icon::Box,
        "浏览器" => Icon::ArrowUp,
        "编辑" => Icon::Pencil,
        "取消" => Icon::X,
        "删除" => Icon::Trash,
        "保存" => Icon::Save,
        _ => Icon::ChevronRight,
    }
}

pub fn cool_icon_button_style(
    _theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let base = Color::from_rgba8(24, 24, 24, 0.92);
    let hover = Color::from_rgba8(34, 34, 34, 0.95);
    let pressed = Color::from_rgba8(44, 44, 44, 0.95);
    let disabled = Color::from_rgba8(24, 24, 24, 0.55);

    let bg = match status {
        iced::widget::button::Status::Hovered => hover,
        iced::widget::button::Status::Pressed => pressed,
        iced::widget::button::Status::Disabled => disabled,
        _ => base,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() },
        text_color: Color::WHITE,
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(
                if matches!(status, iced::widget::button::Status::Disabled) { 0.0 } else { 0.30 },
            ),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

fn is_dark_theme(theme: &Theme) -> bool {
    let palette = theme.palette();
    palette.background.r + palette.background.g + palette.background.b < 1.5
}

pub fn tile_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let panel_style = settings_panel_style(theme);
    let dark = is_dark_theme(theme);
    let primary = theme.palette().primary;
    let base_bg = match panel_style.background {
        Some(Background::Color(color)) => color,
        _ => theme.extended_palette().background.base.color,
    };
    let border_color = match status {
        iced::widget::button::Status::Hovered => {
            primary.scale_alpha(if dark { 0.34 } else { 0.20 })
        }
        iced::widget::button::Status::Pressed => {
            primary.scale_alpha(if dark { 0.42 } else { 0.26 })
        }
        _ => panel_style.border.color,
    };
    let background = match status {
        iced::widget::button::Status::Hovered => {
            if dark {
                theme.extended_palette().background.weak.color.scale_alpha(0.28)
            } else {
                Color::WHITE.scale_alpha(0.96)
            }
        }
        iced::widget::button::Status::Pressed => {
            if dark {
                theme.extended_palette().background.strong.color.scale_alpha(0.32)
            } else {
                theme.extended_palette().background.weak.color.scale_alpha(0.92)
            }
        }
        _ => base_bg,
    };

    let shadow = iced::Shadow {
        color: Color::BLACK.scale_alpha(if dark { 0.18 } else { 0.08 }),
        offset: iced::Vector::new(0.0, 12.0),
        blur_radius: 24.0,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        border: Border {
            width: panel_style.border.width,
            color: border_color,
            radius: 20.0.into(),
        },
        shadow,
        text_color: theme.palette().text,
        ..Default::default()
    }
}

pub fn icon_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = settings_rounded_button_style(theme, status);
    style.border.radius = 12.0.into();
    style
}

pub fn figma_text_input_style(
    theme: &Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    settings_input_style(theme, status)
}

pub fn tile<Message: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    icon: Icon,
    title: String,
    accent: Color,
    actions: Vec<(&'static str, Message)>,
    primary_action: Message,
) -> Element<'static, Message> {
    let icon_bg = accent.scale_alpha(0.14);
    let icon_fg = accent;

    let icon_el = container(
        icon_svg(icon, 18.0)
            .style(move |_t: &Theme, _| iced::widget::svg::Style { color: Some(icon_fg) }),
    )
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(40.0))
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center)
    .style(move |_theme: &Theme| iced::widget::container::Style {
        background: Some(Background::Color(icon_bg)),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 20.0.into() },
        ..Default::default()
    });

    let title_el = container(
        text(title.clone())
            .size(14)
            .wrapping(iced::widget::text::Wrapping::Word)
            .align_x(iced::alignment::Horizontal::Center)
            .width(Length::Fill),
    )
    .width(Length::Fill);

    let mut actions_row = row![].spacing(10).align_y(iced::Alignment::Center);

    for (label, msg) in actions {
        let icon = action_icon(label);
        let btn_size = 34.0;

        let btn = button(
            container(icon_svg(icon, 14.0).style(move |_t: &Theme, _| iced::widget::svg::Style {
                color: Some(Color::WHITE),
            }))
            .width(Length::Fixed(btn_size))
            .height(Length::Fixed(btn_size))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
        )
        .on_press(msg)
        .style(cool_icon_button_style)
        .padding(0)
        .width(Length::Fixed(btn_size))
        .height(Length::Fixed(btn_size));

        let btn = Tooltip::new(btn, tooltip_bubble(i18n.__(label)), TooltipPosition::Top).gap(8.0);
        actions_row = actions_row.push(btn);
    }

    let content = column![icon_el, title_el, actions_row]
        .spacing(14)
        .width(Length::Fixed(168.0))
        .padding([18.0, 16.0])
        .align_x(iced::alignment::Horizontal::Center);

    button(content).on_press(primary_action).style(tile_button_style).padding(0).into()
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;
