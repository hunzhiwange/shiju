use crate::glass::{
    GlassElevation, ResolvedGlassTokens, glass_container_style, specular_rim_overlay,
};
use crate::system_settings_common::{
    danger_action_btn_style, rounded_action_btn_style, settings_close_button, settings_modal_card,
    settings_modal_header, settings_modal_overlay, settings_muted_text_style, settings_panel_style,
};
use config_ui::DesktopLocale;
use desktop_assets::assets::{self, Icon};
use desktop_i18n::I18n;
use iced::gradient;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::svg::{self, Svg};
use iced::widget::text::Wrapping;
use iced::widget::{Container, Stack, button, column, container, row, scrollable, text};
use iced::{
    Alignment, Background, Border, Color, Degrees, Element, Gradient, Length, Theme, Vector,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
    Summary { success: bool },
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: usize,
    pub kind: ToastKind,
    pub message: String,
    pub localized_message: Option<desktop_i18n::format::Message>,
}

const TOAST_MAX_WIDTH: f32 = 360.0;

fn is_dark_theme(theme: &Theme) -> bool {
    let palette = theme.palette();
    palette.background.r + palette.background.g + palette.background.b < 1.5
}

fn icon_svg(icon: Icon, size: f32, color: Color) -> Svg<'static> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(size)).height(Length::Fixed(size)).style(
        move |theme: &Theme, _status| {
            let color = if is_dark_theme(theme) {
                iced::theme::palette::mix(color, theme.palette().text, 0.30)
            } else {
                color
            };
            svg::Style { color: Some(color) }
        },
    )
}

struct ToastPalette {
    icon: Icon,
    accent: Color,
    background: Color,
    title: &'static str,
}

fn toast_palette(kind: ToastKind) -> ToastPalette {
    match kind {
        ToastKind::Success | ToastKind::Summary { success: true } => ToastPalette {
            icon: Icon::Check,
            accent: Color::from_rgb8(0x28, 0x8F, 0x61),
            background: Color::from_rgb8(0xE8, 0xF7, 0xEF),
            title: "操作已完成",
        },
        ToastKind::Info => ToastPalette {
            icon: Icon::QuestionCircle,
            accent: Color::from_rgb8(0x2A, 0x6F, 0xC2),
            background: Color::from_rgb8(0xE8, 0xF1, 0xFE),
            title: "提示",
        },
        ToastKind::Warning => ToastPalette {
            icon: Icon::QuestionCircle,
            accent: Color::from_rgb8(0xB5, 0x7A, 0x00),
            background: Color::from_rgb8(0xFF, 0xF4, 0xD6),
            title: "请注意",
        },
        ToastKind::Error | ToastKind::Summary { success: false } => ToastPalette {
            icon: Icon::X,
            accent: Color::from_rgb8(0xC5, 0x3E, 0x3E),
            background: Color::from_rgb8(0xFE, 0xEA, 0xEA),
            title: "操作失败",
        },
    }
}

fn toast_icon_badge_style(theme: &Theme, accent: Color) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark_theme(theme) {
            accent.scale_alpha(0.18)
        } else {
            accent.scale_alpha(0.12)
        })),
        border: Border {
            width: 1.0,
            color: accent.scale_alpha(if is_dark_theme(theme) { 0.36 } else { 0.18 }),
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

fn toast_message_text_color(theme: &Theme) -> Color {
    if is_dark_theme(theme) {
        theme.extended_palette().background.base.text.scale_alpha(0.94)
    } else {
        theme.palette().text.scale_alpha(0.88)
    }
}

fn toast_vertical_gradient(top: Color, bottom: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
    ))
}

fn toast_card_style(
    theme: &Theme,
    accent: Color,
    background: Color,
) -> iced::widget::container::Style {
    let mut style = settings_panel_style(theme);
    let is_dark = is_dark_theme(theme);
    let (top, bottom) = if is_dark {
        let tinted = iced::theme::palette::mix(
            theme.extended_palette().background.base.color,
            background,
            0.08,
        );
        (
            iced::theme::palette::mix(tinted, Color::WHITE, 0.05).scale_alpha(0.94),
            tinted.scale_alpha(0.96),
        )
    } else {
        let tinted = iced::theme::palette::mix(Color::WHITE, background, 0.65);
        (
            iced::theme::palette::mix(tinted, Color::WHITE, 0.30).scale_alpha(0.96),
            tinted.scale_alpha(0.94),
        )
    };
    style.background = Some(toast_vertical_gradient(top, bottom));
    style.border = Border {
        width: 1.0,
        color: accent.scale_alpha(if is_dark { 0.38 } else { 0.22 }),
        radius: 12.0.into(),
    };
    style.shadow = iced::Shadow {
        color: if is_dark {
            Color::BLACK.scale_alpha(0.34)
        } else {
            Color::from_rgb8(15, 23, 42).scale_alpha(0.10)
        },
        offset: Vector::new(0.0, 14.0),
        blur_radius: 26.0,
    };
    style
}

pub fn toast_card_glass_style(
    tokens: &ResolvedGlassTokens,
    kind: ToastKind,
) -> iced::widget::container::Style {
    let palette = toast_palette(kind);
    let radius = tokens.radius_md.max(12.0);
    let mut style = glass_container_style(tokens, GlassElevation::Elevated, radius);
    let accent_alpha = if tokens.is_dark { 0.34 } else { 0.22 };
    let border_mix = if tokens.is_dark { 0.32 } else { 0.24 };
    let accent_border = palette.accent.scale_alpha(accent_alpha);
    style.border.color = Color {
        r: tokens.hairline.r + (accent_border.r - tokens.hairline.r) * border_mix,
        g: tokens.hairline.g + (accent_border.g - tokens.hairline.g) * border_mix,
        b: tokens.hairline.b + (accent_border.b - tokens.hairline.b) * border_mix,
        a: tokens.hairline.a.max(accent_border.a),
    };
    style
}

pub fn view<Message: Clone + 'static>(
    toast: Option<&Toast>,
    locale: DesktopLocale,
    retry_message: Option<Message>,
) -> Element<'static, Message> {
    let Some(toast) = toast else {
        return container(text("")).width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into();
    };

    let palette = toast_palette(toast.kind);
    let accent = palette.accent;
    let background = palette.background;
    let i18n = I18n::new(locale);
    let message = toast
        .localized_message
        .as_ref()
        .map(|message| message.render(i18n).expect("valid toast template"))
        .unwrap_or_else(|| toast.message.clone());
    if matches!(toast.kind, ToastKind::Summary { .. }) {
        let icon = container(icon_svg(palette.icon, 11.0, Color::WHITE))
            .center_x(18)
            .center_y(18)
            .style(move |_| {
                container::Style::default().background(accent).border(iced::border::rounded(9))
            });
        return container(
            row![icon, text(message).size(13).wrapping(Wrapping::WordOrGlyph)]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .max_width(540)
        .style(|theme| {
            let palette = theme.palette();
            let is_dark = is_dark_theme(theme);
            let (top, bottom, border_color, shadow_color) = if is_dark {
                let base = palette.background;
                (
                    iced::theme::palette::mix(base, Color::WHITE, 0.05).scale_alpha(0.94),
                    base.scale_alpha(0.96),
                    Color::WHITE.scale_alpha(0.10),
                    Color::BLACK.scale_alpha(0.32),
                )
            } else {
                (
                    Color::from_rgba8(255, 255, 255, 0.98),
                    Color::from_rgba8(246, 248, 253, 0.95),
                    Color::from_rgba8(15, 23, 42, 0.09),
                    Color::from_rgb8(15, 23, 42).scale_alpha(0.12),
                )
            };
            container::Style {
                background: Some(toast_vertical_gradient(top, bottom)),
                text_color: Some(palette.text),
                border: Border { color: border_color, width: 1.0, radius: 11.0.into() },
                shadow: iced::Shadow {
                    color: shadow_color,
                    offset: Vector::new(0.0, 6.0),
                    blur_radius: 18.0,
                },
                ..Default::default()
            }
        })
        .into();
    }
    let title = i18n.__(palette.title);
    let label = if message.is_empty() { title.to_owned() } else { format!("{title} · {message}") };

    let icon_badge = container(icon_svg(palette.icon, 14.0, accent))
        .width(Length::Fixed(34.0))
        .height(Length::Fixed(34.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |theme: &Theme| toast_icon_badge_style(theme, accent));

    let mut content = row![
        icon_badge,
        text(label).size(13).width(Length::Fill).wrapping(Wrapping::WordOrGlyph).style(
            |theme: &Theme| iced::widget::text::Style {
                color: Some(toast_message_text_color(theme)),
            }
        )
    ]
    .width(Length::Fill)
    .spacing(10)
    .align_y(Alignment::Center);
    let width = if let Some(message) = retry_message {
        content = content.push(
            button(text(i18n.__("重试")).size(12))
                .padding([6, 10])
                .style(rounded_action_btn_style)
                .on_press(message),
        );
        Length::Fixed(TOAST_MAX_WIDTH)
    } else {
        Length::Shrink
    };

    container(content)
        .padding([8, 14])
        .style(move |theme: &Theme| toast_card_style(theme, accent, background))
        .width(width)
        .max_width(TOAST_MAX_WIDTH)
        .into()
}

pub fn view_with_glass<Message: Clone + 'static>(
    toast: Option<&Toast>,
    locale: DesktopLocale,
    retry_message: Option<Message>,
    tokens: &ResolvedGlassTokens,
) -> Element<'static, Message> {
    let Some(toast) = toast else {
        return container(text("")).width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into();
    };

    let palette = toast_palette(toast.kind);
    let accent = palette.accent;
    let i18n = I18n::new(locale);
    let message = toast
        .localized_message
        .as_ref()
        .map(|message| message.render(i18n).expect("valid toast template"))
        .unwrap_or_else(|| toast.message.clone());
    let radius = tokens.radius_md.max(12.0);
    let card_style = toast_card_glass_style(tokens, toast.kind);
    let text_color = tokens.text_primary;

    if matches!(toast.kind, ToastKind::Summary { .. }) {
        let icon = container(icon_svg(palette.icon, 11.0, Color::WHITE))
            .center_x(18)
            .center_y(18)
            .style(move |_| {
                container::Style::default().background(accent).border(iced::border::rounded(9))
            });
        let card = container(
            row![icon, text(message).size(13).wrapping(Wrapping::WordOrGlyph).color(text_color)]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .max_width(540)
        .style(move |_| card_style);
        return Stack::new()
            .push(card)
            .push(specular_rim_overlay(tokens, GlassElevation::Elevated, radius))
            .into();
    }

    let title = i18n.__(palette.title);
    let label = if message.is_empty() { title.to_owned() } else { format!("{title} · {message}") };

    let icon_badge = container(icon_svg(palette.icon, 14.0, accent))
        .width(Length::Fixed(34.0))
        .height(Length::Fixed(34.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |theme: &Theme| toast_icon_badge_style(theme, accent));

    let mut content = row![
        icon_badge,
        text(label).size(13).width(Length::Fill).wrapping(Wrapping::WordOrGlyph).color(text_color)
    ]
    .width(Length::Fill)
    .spacing(10)
    .align_y(Alignment::Center);

    let width = if let Some(message) = retry_message {
        content = content.push(
            button(text(i18n.__("重试")).size(12))
                .padding([6, 10])
                .style(rounded_action_btn_style)
                .on_press(message),
        );
        Length::Fixed(TOAST_MAX_WIDTH)
    } else {
        Length::Shrink
    };

    let card = container(content)
        .padding([8, 14])
        .style(move |_| card_style)
        .width(width)
        .max_width(TOAST_MAX_WIDTH);

    Stack::new()
        .push(card)
        .push(specular_rim_overlay(tokens, GlassElevation::Elevated, radius))
        .into()
}

pub fn modal_with_feedback<'a, Message: Clone + 'a>(
    card: Container<'a, Message>,
    feedback: Option<Element<'a, Message>>,
) -> Container<'a, Message> {
    let mut content = column![card].spacing(8).align_x(Alignment::Center);
    if let Some(feedback) = feedback {
        let feedback = scrollable(container(feedback).padding([0, 7]))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)));
        content = content.push(container(feedback).max_height(116));
    }
    container(content).padding(12)
}

pub fn confirm_dialog<'a, Message: Clone + 'static>(
    title: impl Into<String>,
    body: impl Into<String>,
    confirm_label: &'a str,
    cancel_label: &'a str,
    confirm_message: Message,
    cancel_message: Message,
) -> Element<'a, Message> {
    let header = settings_modal_header(
        text(title.into()).size(18),
        settings_close_button(cancel_message.clone()),
    );
    let body = scrollable(
        container(text(body.into()).size(13).style(settings_muted_text_style))
            .padding([0, 7])
            .width(Length::Fill),
    )
    .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
    .width(Length::Fill);
    let actions = container(
        row![
            button(text(cancel_label).size(13))
                .style(rounded_action_btn_style)
                .padding([8, 14])
                .on_press(cancel_message.clone()),
            button(text(confirm_label).size(13))
                .style(danger_action_btn_style)
                .padding([8, 14])
                .on_press(confirm_message),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap(),
    )
    .align_right(Length::Fill);
    let card =
        settings_modal_card(column![header, container(body).max_height(150), actions].spacing(16))
            .width(420);

    settings_modal_overlay(None, cancel_message, container(card).padding(12))
}

#[cfg(test)]
#[path = "toast_tests.rs"]
mod tests;

pub fn show_toast(
    active: &mut Option<Toast>,
    next_id: &mut usize,
    kind: ToastKind,
    message: String,
) -> usize {
    let id = *next_id;
    *next_id += 1;
    *active = Some(Toast { localized_message: None, id, kind, message });
    id
}

pub fn localized_toast_message(
    source: &str,
    arguments: Vec<desktop_i18n::format::Argument>,
) -> (String, desktop_i18n::format::Message) {
    let message = desktop_i18n::format::Message::new(source, arguments);
    let fallback = message
        .render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
        .expect("valid toast template");
    (fallback, message)
}

pub struct State {
    pub active_toast: Option<Toast>,
    pub next_toast_id: usize,
}
impl State {
    pub fn new() -> Self {
        Self { active_toast: None, next_toast_id: 0 }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

pub fn show_supplemental_error(
    active: &mut Option<Toast>,
    next_id: &mut usize,
    error: String,
) -> Option<usize> {
    if active.is_some() {
        return None;
    }
    Some(show_toast(active, next_id, ToastKind::Error, error))
}
