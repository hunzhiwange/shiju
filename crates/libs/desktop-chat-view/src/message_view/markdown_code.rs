use super::layout::{
    message_action_button_style, message_action_icon_color, message_meta_text_color,
};
use super::markdown::markdown_visual_contract;
use super::styles::fallback_glass_tokens;
use crate::presentation::icon_svg;
use desktop_assets::assets::Icon;
use desktop_chat_tools::tool_text_support::chat_text_font;
use desktop_i18n::I18n;
use desktop_ui_controls::glass::{GlassElevation, ResolvedGlassTokens, glass_container_style};
use desktop_ui_controls::mermaid::ExportFormat;
use iced::gradient;
use iced::widget::{Space, button, column, container, row, svg, text};
use iced::{
    Alignment, Background, Border, Color, Degrees, Element, Gradient, Length, Shadow, Theme, Vector,
};

pub fn is_package_command(line: &str) -> bool {
    let mut words = line.trim_start().split_ascii_whitespace();
    let Some("pnpm" | "npm" | "yarn" | "bun") = words.next() else {
        return false;
    };
    let Some(action) = words.next() else {
        return false;
    };
    matches!(
        action,
        "add"
            | "install"
            | "remove"
            | "update"
            | "run"
            | "exec"
            | "dlx"
            | "dev"
            | "start"
            | "build"
            | "test"
            | "lint"
            | "typecheck"
            | "preview"
    ) || (action.contains(':')
        && action.split(':').all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        }))
}

pub fn code_block_view<'a, M: Clone + 'static>(
    i18n: I18n,
    copied: bool,
    on_copy: impl Fn() -> M + 'a,
    on_export: Option<impl Fn(ExportFormat) -> M + Clone + 'a>,
    language: Option<&'a str>,
    code: &'a str,
    body: Element<'a, M>,
) -> Element<'a, M> {
    let icon = if copied { Icon::Check } else { Icon::Copy };
    let label = if copied { i18n.__("已复制") } else { i18n.__("复制") };
    let copy = button(
        row![
            icon_svg(icon).width(12).height(12).style(move |theme, status| svg::Style {
                color: Some(message_action_icon_color(theme, status, copied, false, false)),
            }),
            text(label).size(12).font(chat_text_font()),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(|theme, status| message_action_button_style(theme, status, false));
    let copy = if code.is_empty() { copy } else { copy.on_press_with(on_copy) };

    // Language tag and localized action labels stay in chat_text_font() so non-ASCII text
    // never renders with Font::MONOSPACE.
    let mut header = row![
        text(language.unwrap_or_else(|| i18n.__("代码")))
            .size(12)
            .font(chat_text_font())
            .style(|theme| text::Style { color: Some(message_meta_text_color(theme, false)) }),
        Space::new().width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if cfg!(not(target_arch = "wasm32"))
        && let Some(export) = on_export
    {
        for (label, format) in [("SVG", ExportFormat::Svg), ("PNG", ExportFormat::Png)] {
            let export = export.clone();
            header = header.push(
                button(
                    row![
                        icon_svg(Icon::Download).width(12).height(12).style(|theme, status| {
                            svg::Style {
                                color: Some(message_action_icon_color(
                                    theme, status, false, false, false,
                                )),
                            }
                        }),
                        text(label).size(12).font(chat_text_font()),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([4, 8])
                .style(|theme, status| message_action_button_style(theme, status, false))
                .on_press_with(move || export(format)),
            );
        }
    }
    let header = header.push(copy);
    let divider = container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(code_block_header_divider_style);

    container(column![header, divider, body].spacing(6))
        .padding(markdown_visual_contract().code_padding)
        .width(Length::Fill)
        .style(code_block_style)
        .into()
}

fn mix_color(from: Color, to: Color, factor: f32) -> Color {
    let t = factor.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

pub fn code_block_header_divider_style(theme: &Theme) -> container::Style {
    let resolved = fallback_glass_tokens(theme);
    container::Style {
        background: Some(Background::Color(resolved.hairline)),
        ..Default::default()
    }
}

pub fn code_block_style(theme: &Theme) -> container::Style {
    code_block_style_with_tokens(theme, None)
}

pub fn code_block_style_with_tokens(
    theme: &Theme,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let contract = markdown_visual_contract();
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    let mut style =
        glass_container_style(&resolved, GlassElevation::Card, contract.code_corner_radius);
    if !resolved.is_dark {
        let slate = Color::from_rgb8(15, 23, 42);
        let top = mix_color(resolved.glass_card_top, slate, 0.025);
        let bottom = mix_color(resolved.glass_card_bottom, slate, 0.04);
        style.background = Some(Background::Gradient(Gradient::Linear(
            gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
        )));
    }
    style.border = Border {
        width: contract.code_border_width,
        color: resolved.hairline,
        radius: contract.code_corner_radius.into(),
    };
    style.shadow = Shadow {
        color: style.shadow.color.scale_alpha(0.55),
        offset: Vector::new(0.0, 4.0),
        blur_radius: 12.0,
    };
    style
}
