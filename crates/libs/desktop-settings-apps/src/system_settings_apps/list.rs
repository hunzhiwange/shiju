use super::Action;
use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::system_settings_common::*;
use iced::{Alignment, Element, Theme, widget::{button, row, svg, text}};
use vw_api_app_identity::AppId;

fn icon(icon: Icon, size: f32) -> svg::Svg<'static> {
    icon_svg(icon, size).style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}
pub(super) fn action<'a, M: Clone + 'static>(
    label: &'a str,
    glyph: Icon,
    event: Action,
    enabled: bool,
    message: impl Fn(Action) -> M + Copy + 'static,
) -> Element<'a, M> {
    button(
        row![icon(glyph, 14.), text(label).size(SETTINGS_CONTROL_TEXT_SIZE)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([8, 11])
    .style(rounded_action_btn_style)
    .on_press_maybe(enabled.then_some(message(event)))
    .into()
}

pub fn brand_icon<M: 'static>(app: AppId, size: f32) -> Element<'static, M> {
    let (glyph, monochrome) = match app {
        AppId::Claude | AppId::ClaudeDesktop => (Some(Icon::AppClaudeCode), false),
        AppId::Codex | AppId::Gemini => (None, false),
        AppId::OpenCode => (Some(Icon::AppOpenCode), true),
        AppId::OpenClaw => (Some(Icon::AppOpenClaw), false),
        AppId::Pi | AppId::Omp => (Some(Icon::AppPi), true),
        AppId::Kimi => (Some(Icon::AppKimiCode), false),
        AppId::Agy => (Some(Icon::AppAntigravity), false),
        _ => (None, false),
    };
    if let Some(glyph) = glyph {
        if monochrome { icon(glyph, size).into() } else { icon_svg(glyph, size).into() }
    } else {
        match app {
            AppId::Codex => svg::Svg::new(assets::get_provider_icon("openai"))
                .width(size)
                .height(size)
                .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
                .into(),
            AppId::Gemini => {
                static GEMINI: std::sync::LazyLock<svg::Handle> = std::sync::LazyLock::new(|| {
                    svg::Handle::from_memory(
                        include_bytes!("../../../../../assets/icons/app/gemini-brand.svg")
                            .as_slice(),
                    )
                });
                svg::Svg::new(GEMINI.clone()).width(size).height(size).into()
            }
            AppId::GrokBuild => svg::Svg::new(assets::get_provider_icon("xai"))
                .width(size)
                .height(size)
                .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
                .into(),
            AppId::Mcode => {
                svg::Svg::new(assets::get_provider_icon("minimax")).width(size).height(size).into()
            }
            AppId::Dsh => {
                svg::Svg::new(assets::get_provider_icon("deepseek")).width(size).height(size).into()
            }
            AppId::Hermes => iced::widget::image(assets::get_image(Icon::AppHermes))
                .width(size)
                .height(size)
                .into(),
            _ => icon(Icon::Terminal, size).into(),
        }
    }
}
