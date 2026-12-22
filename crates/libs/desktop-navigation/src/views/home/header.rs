use iced::widget::svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{button, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Vector};

use desktop_assets::assets::Icon;
use desktop_ui_controls::system_settings_common::settings_panel_style;

#[derive(Debug, Clone)]
pub enum Message {
    OpenFolderPressed,
    OpenProjectPressed,
    OpenProjects,
    OpenApps,
    #[cfg(not(target_arch = "wasm32"))]
    OpenFileEditor,
    #[cfg(not(target_arch = "wasm32"))]
    OpenStickies,
    #[cfg(not(target_arch = "wasm32"))]
    OpenMemos,
    #[cfg(not(target_arch = "wasm32"))]
    OpenShijuKnowledge,
    #[cfg(not(target_arch = "wasm32"))]
    OpenExperts,
    #[cfg(not(target_arch = "wasm32"))]
    OpenSkills,
    #[cfg(not(target_arch = "wasm32"))]
    OpenConnectors,
    HomeAppsBarScrollChanged(f32),
}

use super::common::{icon_svg, is_dark_theme, primary_button, secondary_button};

pub fn render(i18n: desktop_i18n::I18n, scroll_id: iced::widget::Id) -> Element<'static, Message> {
    let choose = primary_button(i18n.__("选择文件夹"), Message::OpenFolderPressed);
    let open = secondary_button(i18n.__("打开最近的项目"), Message::OpenProjectPressed);
    let manage = secondary_button(i18n.__("项目管理"), Message::OpenProjects);

    let switches_row = row![
        app_chip(Icon::Grid1x2, i18n.__("应用中心"), iced::color!(0x3585d6), Message::OpenApps),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    #[cfg(not(target_arch = "wasm32"))]
    let switches_row = switches_row.extend(
        [
            (
                Icon::FileText,
                i18n.__("文件编辑器"),
                iced::color!(0x6563c9),
                Message::OpenFileEditor,
            ),
            (Icon::Sticky, i18n.__("便签"), iced::color!(0xd59223), Message::OpenStickies),
            (Icon::PencilSquare, i18n.__("备忘录"), iced::color!(0x27856c), Message::OpenMemos),
            (
                Icon::Journals,
                i18n.__("识矩知识库"),
                iced::color!(0x158ea5),
                Message::OpenShijuKnowledge,
            ),
            (Icon::Person, i18n.__("专家"), iced::color!(0x545acc), Message::OpenExperts),
            (Icon::Wrench, i18n.__("技能"), iced::color!(0x2b8877), Message::OpenSkills),
            (Icon::Link, i18n.__("连接器"), iced::color!(0xc85458), Message::OpenConnectors),
        ]
        .into_iter()
        .filter(|(_, _, _, message)| desktop_ui_controls::shiju_cloud_enabled()
            || !matches!(message, Message::OpenShijuKnowledge | Message::OpenConnectors))
        .map(|(icon, label, accent, message)| app_chip(icon, label, accent, message)),
    );

    let switches = scrollable(switches_row)
        .id(scroll_id)
        .on_scroll(|viewport| home_apps_bar_scroll_changed(viewport.relative_offset().x))
        .direction(iced::widget::scrollable::Direction::Horizontal(
            iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Shrink)
        .width(Length::Fill);

    container(
        row![
            row![text(i18n.__("应用")).size(18)].spacing(4).align_y(Alignment::Center),
            container(switches).width(Length::Fill).center_x(Length::Fill),
            row![open, choose, manage].spacing(10).align_y(Alignment::Center),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .style(header_container_style)
    .into()
}

fn home_apps_bar_scroll_changed(relative_x: f32) -> Message {
    Message::HomeAppsBarScrollChanged(relative_x)
}

fn header_container_style(theme: &Theme) -> iced::widget::container::Style {
    let mut style = settings_panel_style(theme);
    style.border.width = 0.0;
    style.border.color = Color::TRANSPARENT;
    style.border.radius = 20.0.into();
    style
}

fn app_chip_icon_style(accent: Color) -> svg::Style {
    svg::Style { color: Some(accent) }
}

fn app_chip_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    accent: Color,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let hovered = matches!(status, iced::widget::button::Status::Hovered);
    let background_alpha = match status {
        button::Status::Hovered => 0.22,
        button::Status::Pressed => 0.30,
        _ => 0.14,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(accent.scale_alpha(background_alpha))),
        border: Border {
            width: 1.0,
            color: if hovered {
                accent.scale_alpha(0.34)
            } else {
                palette.background.strong.color.scale_alpha(0.72)
            },
            radius: 999.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(if is_dark_theme(theme) { 0.14 } else { 0.05 }),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 16.0,
        },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

fn app_chip_tooltip_style() -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Color::from_rgba8(24, 24, 24, 0.96).into()),
        text_color: Some(Color::WHITE),
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 8.0.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.40),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        snap: false,
    }
}

fn app_chip<'a>(icon: Icon, label: &'a str, accent: Color, on: Message) -> Element<'a, Message> {
    let icon =
        icon_svg(icon, 14.0).style(move |_theme: &Theme, _status| app_chip_icon_style(accent));

    let button = button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(on)
    .width(Length::Fixed(34.0))
    .height(Length::Fixed(34.0))
    .padding(0)
    .style(move |theme: &Theme, status| app_chip_button_style(theme, status, accent));

    let tip_content = container(text(label.to_string()).size(12))
        .padding([6, 8])
        .style(|_theme: &Theme| app_chip_tooltip_style());

    Tooltip::new(button, tip_content, TooltipPosition::Bottom).gap(8.0).into()
}
#[cfg(test)]
#[path = "header_tests.rs"]
mod header_tests;
