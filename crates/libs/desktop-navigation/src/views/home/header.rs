use iced::widget::svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{button, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Vector};

use desktop_assets::assets::Icon;
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, glass_container_style, glass_surface,
};
use desktop_ui_controls::tooltip::tooltip_glass_style;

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

use super::common::{default_glass_tokens, icon_svg, primary_button, secondary_button};

const CHIP_SIZE: f32 = 34.0;
const CHIP_GAP: f32 = 6.0;
const HEADER_RADIUS: f32 = 20.0;

pub fn render<'a, M: 'a>(
    i18n: desktop_i18n::I18n,
    scroll_id: iced::widget::Id,
    search: Element<'a, M>,
    map: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    render_with_glass(i18n, scroll_id, search, None, map)
}

pub fn render_with_glass<'a, M: 'a>(
    i18n: desktop_i18n::I18n,
    scroll_id: iced::widget::Id,
    search: Element<'a, M>,
    glass_tokens: Option<&ResolvedGlassTokens>,
    map: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let choose = primary_button(i18n.__("选择文件夹"), Message::OpenFolderPressed);
    let open = secondary_button(i18n.__("打开最近的项目"), Message::OpenProjectPressed);
    let manage = secondary_button(i18n.__("项目管理"), Message::OpenProjects);

    let mut chips = Vec::new();
    chips.push(app_chip_with_glass(
        Icon::Grid1x2,
        i18n.__("应用中心"),
        iced::color!(0x3585d6),
        Message::OpenApps,
        glass_tokens,
    ));

    #[cfg(not(target_arch = "wasm32"))]
    chips.extend(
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
        .filter(|(_, _, _, message)| {
            desktop_ui_controls::shiju_cloud_enabled()
                || !matches!(message, Message::OpenShijuKnowledge | Message::OpenConnectors)
        })
        .map(|(icon, label, accent, message)| {
            app_chip_with_glass(icon, label, accent, message, glass_tokens)
        }),
    );

    let apps_width = chips.len() as f32 * (CHIP_SIZE + CHIP_GAP) + CHIP_SIZE;
    let switches_row =
        iced::widget::Row::from_vec(chips).spacing(CHIP_GAP).align_y(Alignment::Center);
    let switches = scrollable(switches_row)
        .id(scroll_id)
        .on_scroll(|viewport| home_apps_bar_scroll_changed(viewport.relative_offset().x))
        .direction(iced::widget::scrollable::Direction::Horizontal(
            iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Shrink)
        .width(Length::Fill);

    let switches = Element::from(switches).map(map);
    let apps = row![switches, container(search).center_x(CHIP_SIZE)]
        .width(apps_width)
        .spacing(CHIP_GAP)
        .align_y(Alignment::Center);
    let actions = row![open, choose, manage].spacing(10).align_y(Alignment::Center);
    let content = row![
        row![text(i18n.__("应用")).size(18)].spacing(4).align_y(Alignment::Center),
        container(apps).width(Length::Fill),
        Element::from(actions).map(map),
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    if let Some(tokens) = glass_tokens {
        let config = GlassSurfaceConfig {
            elevation: GlassElevation::Card,
            radius: HEADER_RADIUS,
            show_top_specular: true,
            padding: Padding::from([14, 18]),
            ..Default::default()
        };
        return container(glass_surface(
            container(content).width(Length::Fill).into(),
            tokens,
            config,
        ))
        .width(Length::Fill)
        .into();
    }

    container(content).padding([14, 18]).width(Length::Fill).style(header_container_style).into()
}

fn home_apps_bar_scroll_changed(relative_x: f32) -> Message {
    Message::HomeAppsBarScrollChanged(relative_x)
}

pub fn header_container_glass_style(
    tokens: &ResolvedGlassTokens,
) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Card, HEADER_RADIUS)
}

fn header_container_style(theme: &Theme) -> iced::widget::container::Style {
    header_container_glass_style(&default_glass_tokens(theme))
}

fn app_chip_icon_style(accent: Color) -> svg::Style {
    svg::Style { color: Some(accent) }
}

fn app_chip_button_glass_style(
    tokens: &ResolvedGlassTokens,
    status: iced::widget::button::Status,
    accent: Color,
) -> iced::widget::button::Style {
    let hovered = matches!(status, iced::widget::button::Status::Hovered);
    let pressed = matches!(status, iced::widget::button::Status::Pressed);
    let background_alpha = match status {
        button::Status::Hovered => 0.22,
        button::Status::Pressed => 0.30,
        _ => 0.14,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(accent.scale_alpha(background_alpha))),
        border: Border {
            width: 1.0,
            color: if pressed {
                accent.scale_alpha(if tokens.is_dark { 0.46 } else { 0.38 })
            } else if hovered {
                accent.scale_alpha(if tokens.is_dark { 0.38 } else { 0.34 })
            } else {
                tokens.hairline
            },
            radius: 999.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(if tokens.is_dark { 0.14 } else { 0.05 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: if hovered { 16.0 } else { 12.0 },
        },
        text_color: tokens.text_primary,
        ..Default::default()
    }
}

fn app_chip_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    accent: Color,
) -> iced::widget::button::Style {
    app_chip_button_glass_style(&default_glass_tokens(theme), status, accent)
}

fn app_chip_tooltip_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    tooltip_glass_style(tokens)
}

fn app_chip_tooltip_style(theme: &Theme) -> iced::widget::container::Style {
    app_chip_tooltip_glass_style(&default_glass_tokens(theme))
}

#[cfg(test)]
fn app_chip<'a>(icon: Icon, label: &'a str, accent: Color, on: Message) -> Element<'a, Message> {
    app_chip_with_glass(icon, label, accent, on, None)
}

fn app_chip_with_glass<'a>(
    icon: Icon,
    label: &'a str,
    accent: Color,
    on: Message,
    glass_tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, Message> {
    let icon =
        icon_svg(icon, 14.0).style(move |_theme: &Theme, _status| app_chip_icon_style(accent));
    let tokens_copy = glass_tokens.cloned();

    let button = button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(on)
    .width(Length::Fixed(CHIP_SIZE))
    .height(Length::Fixed(CHIP_SIZE))
    .padding(0)
    .style(move |theme: &Theme, status| match &tokens_copy {
        Some(tokens) => app_chip_button_glass_style(tokens, status, accent),
        None => app_chip_button_style(theme, status, accent),
    });

    let tip_tokens = glass_tokens.cloned();
    let tip_content =
        container(text(label.to_string()).size(12)).padding([6, 8]).style(move |theme: &Theme| {
            match &tip_tokens {
                Some(tokens) => app_chip_tooltip_glass_style(tokens),
                None => app_chip_tooltip_style(theme),
            }
        });

    Tooltip::new(button, tip_content, TooltipPosition::Bottom).gap(8.0).into()
}
#[cfg(test)]
#[path = "header_tests.rs"]
mod header_tests;
