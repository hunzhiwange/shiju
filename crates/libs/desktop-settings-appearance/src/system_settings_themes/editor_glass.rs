use std::fmt;

use desktop_i18n::I18n;
use desktop_theme::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, ThemeChrome, WindowBackdropPreference,
};
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_group_heading, settings_muted_text_style, settings_select,
};
use iced::widget::{button, column, container, row, slider, text};
use iced::{Alignment, Border, Element, Font, Length, Theme};

use super::View;
use super::editor::{field_row_with_help, theme_form_group};
use super::messages::ThemesMessage;
use super::state::{ThemeEditorDraft, ThemeGlassPreset};

pub const MAX_BLUR_RADIUS_PX: u8 = 48;
pub const MAX_SPECULAR_INTENSITY: u8 = 100;
pub const MAX_HAIRLINE_ALPHA: u8 = 100;
pub const MAX_SIDEBAR_FADE_PX: u16 = 120;

pub fn apply_glass_preset(draft: &mut ThemeEditorDraft, preset: ThemeGlassPreset) {
    let style = match preset {
        ThemeGlassPreset::ObsidianGlass => GlassStyle::Obsidian,
        ThemeGlassPreset::LiquidGlass => GlassStyle::Liquid,
        ThemeGlassPreset::ClassicFrosted => GlassStyle::Frosted,
        ThemeGlassPreset::SolidMinimal => GlassStyle::Solid,
    };
    let mut chrome = ThemeChrome::default();
    apply_glass_style_defaults(&mut chrome, style);
    draft.glass_style = chrome.glass_style;
    draft.blur_radius_px = chrome.blur_radius_px;
    draft.specular_intensity = chrome.specular_intensity;
    draft.hairline_alpha = chrome.hairline_alpha;
    draft.ambient_glow = chrome.ambient_glow;
    draft.window_backdrop = chrome.window_backdrop;
    draft.chrome_density = chrome.chrome_density;
    draft.sidebar_alpha = chrome.sidebar_alpha;
    draft.topbar_alpha = chrome.topbar_alpha;
    draft.modal_alpha = chrome.modal_alpha;
    draft.sidebar_fade_px = chrome.sidebar_fade_px;
}

pub(super) fn apply_glass_style_defaults(chrome: &mut ThemeChrome, style: GlassStyle) {
    chrome.glass_style = Some(style);
    match style {
        GlassStyle::Obsidian => {
            chrome.blur_radius_px = Some(24);
            chrome.specular_intensity = Some(74);
            chrome.hairline_alpha = Some(8);
            chrome.ambient_glow = Some(AmbientGlowStyle::FrostStardust);
            chrome.window_backdrop = Some(WindowBackdropPreference::Vibrancy);
            chrome.chrome_density = Some(ChromeDensity::Balanced);
            chrome.sidebar_alpha = Some(226);
            chrome.topbar_alpha = Some(220);
            chrome.modal_alpha = Some(240);
            chrome.sidebar_fade_px = Some(28);
        }
        GlassStyle::Liquid => {
            chrome.blur_radius_px = Some(32);
            chrome.specular_intensity = Some(84);
            chrome.hairline_alpha = Some(10);
            chrome.ambient_glow = Some(AmbientGlowStyle::Aurora);
            chrome.window_backdrop = Some(WindowBackdropPreference::LiquidGlass);
            chrome.chrome_density = Some(ChromeDensity::Minimal);
            chrome.sidebar_alpha = Some(196);
            chrome.topbar_alpha = Some(190);
            chrome.modal_alpha = Some(228);
            chrome.sidebar_fade_px = Some(36);
        }
        GlassStyle::Frosted => {
            chrome.blur_radius_px = Some(18);
            chrome.specular_intensity = Some(54);
            chrome.hairline_alpha = Some(8);
            chrome.ambient_glow = Some(AmbientGlowStyle::Subtle);
            chrome.window_backdrop = Some(WindowBackdropPreference::Mica);
            chrome.chrome_density = Some(ChromeDensity::Balanced);
            chrome.sidebar_alpha = Some(218);
            chrome.topbar_alpha = Some(214);
            chrome.modal_alpha = Some(236);
            chrome.sidebar_fade_px = Some(24);
        }
        GlassStyle::Solid => {
            chrome.blur_radius_px = Some(0);
            chrome.specular_intensity = Some(0);
            chrome.hairline_alpha = Some(8);
            chrome.ambient_glow = Some(AmbientGlowStyle::None);
            chrome.window_backdrop = Some(WindowBackdropPreference::None);
            chrome.chrome_density = Some(ChromeDensity::Balanced);
            chrome.sidebar_alpha = None;
            chrome.topbar_alpha = None;
            chrome.modal_alpha = None;
            chrome.sidebar_fade_px = Some(0);
        }
    }
}

pub fn glass_style_label(i18n: I18n, style: GlassStyle) -> &'static str {
    match style {
        GlassStyle::Solid => i18n.__("纯色实底"),
        GlassStyle::Frosted => i18n.__("经典磨砂"),
        GlassStyle::Liquid => i18n.__("液态玻璃"),
        GlassStyle::Obsidian => i18n.__("黑曜石玻璃"),
    }
}

pub fn ambient_glow_label(i18n: I18n, style: AmbientGlowStyle) -> &'static str {
    match style {
        AmbientGlowStyle::None => i18n.__("无微光"),
        AmbientGlowStyle::Subtle => i18n.__("克制微晕"),
        AmbientGlowStyle::FrostStardust => i18n.__("冰霜星尘"),
        AmbientGlowStyle::Aurora => i18n.__("极光呼吸"),
    }
}

pub fn window_backdrop_label(i18n: I18n, pref: WindowBackdropPreference) -> &'static str {
    match pref {
        WindowBackdropPreference::None => i18n.__("无"),
        WindowBackdropPreference::Vibrancy => i18n.__("系统毛玻璃"),
        WindowBackdropPreference::Mica => i18n.__("云母 Mica"),
        WindowBackdropPreference::Acrylic => i18n.__("亚克力 Acrylic"),
        WindowBackdropPreference::LiquidGlass => i18n.__("液态玻璃"),
    }
}

pub fn chrome_density_label(i18n: I18n, density: ChromeDensity) -> &'static str {
    match density {
        ChromeDensity::Minimal => i18n.__("极简留白"),
        ChromeDensity::Balanced => i18n.__("均衡"),
        ChromeDensity::Compact => i18n.__("紧凑"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SelectChoice<T: Copy + PartialEq + Eq> {
    value: T,
    label: &'static str,
}

impl<T: Copy + PartialEq + Eq> fmt::Display for SelectChoice<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}

fn ascii_badge<'a, Message: 'a>(value: String) -> Element<'a, Message> {
    container(text(value).size(12).font(Font::MONOSPACE))
        .padding([4, 8])
        .style(|theme: &Theme| {
            let palette = theme.palette();
            iced::widget::container::Style {
                background: Some(palette.text.scale_alpha(0.08).into()),
                border: Border {
                    radius: 6.0.into(),
                    width: 1.0,
                    color: palette.text.scale_alpha(0.14),
                },
                ..Default::default()
            }
        })
        .into()
}

fn localized_badge<'a, Message: 'a>(label: &'static str) -> Element<'a, Message> {
    container(text(label).size(12).style(settings_muted_text_style))
        .padding([4, 8])
        .style(|theme: &Theme| {
            let palette = theme.palette();
            iced::widget::container::Style {
                background: Some(palette.text.scale_alpha(0.06).into()),
                border: Border {
                    radius: 6.0.into(),
                    width: 1.0,
                    color: palette.text.scale_alpha(0.12),
                },
                ..Default::default()
            }
        })
        .into()
}

fn numeric_slider_control<'a, Message: Clone + 'static>(
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    badge_text: String,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    row![slider(range, value, on_change).step(1.0).width(Length::Fill), ascii_badge(badge_text),]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

fn optional_alpha_slider_control<'a, Message: Clone + 'static>(
    i18n: I18n,
    value: Option<u8>,
    default_preview: u8,
    on_change: impl Fn(Option<u8>) -> Message + Copy + 'static,
) -> Element<'a, Message> {
    let displayed = value.unwrap_or(default_preview);
    let badge: Element<'a, Message> = match value {
        Some(alpha) => ascii_badge(alpha.to_string()),
        None => localized_badge(i18n.__("默认")),
    };
    let reset_btn = button(text(i18n.__("重置")).size(11))
        .padding([5, 9])
        .style(rounded_action_btn_style)
        .on_press_maybe(value.is_some().then(|| on_change(None)));
    row![
        slider(0.0..=255.0, f32::from(displayed), move |v| {
            on_change(Some(v.round().clamp(0.0, 255.0) as u8))
        })
        .step(1.0)
        .width(Length::Fill),
        badge,
        reset_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

pub fn view<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    draft: &'a ThemeEditorDraft,
) -> Element<'a, Message> {
    let map = app.map;
    let i18n = I18n::new(app.desktop_locale);

    let current_style = draft.glass_style.unwrap_or(GlassStyle::Liquid);
    let current_blur = draft.blur_radius_px.unwrap_or(match current_style {
        GlassStyle::Solid => 0,
        GlassStyle::Frosted => 20,
        GlassStyle::Liquid => 28,
        GlassStyle::Obsidian => 24,
    });
    let current_specular = draft.specular_intensity.unwrap_or(match current_style {
        GlassStyle::Solid => 0,
        GlassStyle::Frosted => 56,
        GlassStyle::Liquid => 82,
        GlassStyle::Obsidian => 72,
    });
    let current_hairline = draft.hairline_alpha.unwrap_or(8);
    let current_glow = draft.ambient_glow.unwrap_or(match current_style {
        GlassStyle::Liquid => AmbientGlowStyle::Subtle,
        GlassStyle::Solid | GlassStyle::Frosted | GlassStyle::Obsidian => AmbientGlowStyle::None,
    });
    let current_backdrop = draft.window_backdrop.unwrap_or(match current_style {
        GlassStyle::Solid => WindowBackdropPreference::None,
        _ => WindowBackdropPreference::LiquidGlass,
    });
    let current_density = draft.chrome_density.unwrap_or(ChromeDensity::Balanced);
    let current_fade = draft.sidebar_fade_px.unwrap_or(match current_style {
        GlassStyle::Solid => 0,
        _ => 36,
    });

    let style_options: Vec<_> = GlassStyle::ALL
        .iter()
        .copied()
        .map(|value| SelectChoice { value, label: glass_style_label(i18n, value) })
        .collect();
    let style_select = settings_select(
        style_options,
        Some(SelectChoice { value: current_style, label: glass_style_label(i18n, current_style) }),
        move |choice| map(ThemesMessage::DraftGlassStyleChanged(choice.value)),
    )
    .width(Length::Fill);

    let glow_options: Vec<_> = AmbientGlowStyle::ALL
        .iter()
        .copied()
        .map(|value| SelectChoice { value, label: ambient_glow_label(i18n, value) })
        .collect();
    let glow_select = settings_select(
        glow_options,
        Some(SelectChoice { value: current_glow, label: ambient_glow_label(i18n, current_glow) }),
        move |choice| map(ThemesMessage::DraftAmbientGlowChanged(choice.value)),
    )
    .width(Length::Fill);

    let backdrop_options: Vec<_> = WindowBackdropPreference::ALL
        .iter()
        .copied()
        .map(|value| SelectChoice { value, label: window_backdrop_label(i18n, value) })
        .collect();
    let backdrop_select = settings_select(
        backdrop_options,
        Some(SelectChoice {
            value: current_backdrop,
            label: window_backdrop_label(i18n, current_backdrop),
        }),
        move |choice| map(ThemesMessage::DraftWindowBackdropChanged(choice.value)),
    )
    .width(Length::Fill);

    let density_options: Vec<_> = ChromeDensity::ALL
        .iter()
        .copied()
        .map(|value| SelectChoice { value, label: chrome_density_label(i18n, value) })
        .collect();
    let density_select = settings_select(
        density_options,
        Some(SelectChoice {
            value: current_density,
            label: chrome_density_label(i18n, current_density),
        }),
        move |choice| map(ThemesMessage::DraftChromeDensityChanged(choice.value)),
    )
    .width(Length::Fill);

    let material_group = theme_form_group(
        settings_group_heading(i18n.__("玻璃与光影"), i18n.__("玻璃材质风格")),
        [
            field_row_with_help(app, i18n.__("玻璃材质风格"), i18n.__("液态玻璃"), style_select),
            field_row_with_help(
                app,
                i18n.__("模糊半径"),
                "0-48px",
                numeric_slider_control(
                    0.0..=f32::from(MAX_BLUR_RADIUS_PX),
                    f32::from(current_blur),
                    format!("{current_blur}px"),
                    move |v| {
                        map(ThemesMessage::DraftBlurRadiusChanged(
                            v.round().clamp(0.0, f32::from(MAX_BLUR_RADIUS_PX)) as u8,
                        ))
                    },
                ),
            ),
            field_row_with_help(
                app,
                i18n.__("顶边高光强度"),
                "0-100%",
                numeric_slider_control(
                    0.0..=f32::from(MAX_SPECULAR_INTENSITY),
                    f32::from(current_specular),
                    format!("{current_specular}%"),
                    move |v| {
                        map(ThemesMessage::DraftSpecularIntensityChanged(
                            v.round().clamp(0.0, f32::from(MAX_SPECULAR_INTENSITY)) as u8,
                        ))
                    },
                ),
            ),
            field_row_with_help(
                app,
                i18n.__("发丝分割线透明度"),
                "0-100%",
                numeric_slider_control(
                    0.0..=f32::from(MAX_HAIRLINE_ALPHA),
                    f32::from(current_hairline),
                    format!("{current_hairline}%"),
                    move |v| {
                        map(ThemesMessage::DraftHairlineAlphaChanged(
                            v.round().clamp(0.0, f32::from(MAX_HAIRLINE_ALPHA)) as u8,
                        ))
                    },
                ),
            ),
            field_row_with_help(
                app,
                i18n.__("微光氛围"),
                i18n.__("开启悬浮输入舱星尘微光与受光高光效果；低配设备可关闭以节省 GPU"),
                glow_select,
            ),
            field_row_with_help(
                app,
                i18n.__("窗口背景穿透"),
                i18n.__("当前平台不支持系统原生毛玻璃，已自动回退为应用内预模糊玻璃"),
                backdrop_select,
            ),
        ],
    );

    let surfaces_group = theme_form_group(
        settings_group_heading(i18n.__("界面密度"), i18n.__("玻璃与光影")),
        [
            field_row_with_help(app, i18n.__("界面密度"), i18n.__("均衡"), density_select),
            field_row_with_help(
                app,
                i18n.__("侧边栏透明度"),
                "0-255",
                optional_alpha_slider_control(i18n, draft.sidebar_alpha, 224, move |v| {
                    map(ThemesMessage::DraftSidebarAlphaChanged(v))
                }),
            ),
            field_row_with_help(
                app,
                i18n.__("顶栏透明度"),
                "0-255",
                optional_alpha_slider_control(i18n, draft.topbar_alpha, 218, move |v| {
                    map(ThemesMessage::DraftTopbarAlphaChanged(v))
                }),
            ),
            field_row_with_help(
                app,
                i18n.__("弹窗透明度"),
                "0-255",
                optional_alpha_slider_control(i18n, draft.modal_alpha, 238, move |v| {
                    map(ThemesMessage::DraftModalAlphaChanged(v))
                }),
            ),
            field_row_with_help(
                app,
                i18n.__("侧边栏渐隐高度"),
                "0-120px",
                numeric_slider_control(
                    0.0..=f32::from(MAX_SIDEBAR_FADE_PX),
                    f32::from(current_fade),
                    format!("{current_fade}px"),
                    move |v| {
                        map(ThemesMessage::DraftSidebarFadePxChanged(
                            v.round().clamp(0.0, f32::from(MAX_SIDEBAR_FADE_PX)) as u16,
                        ))
                    },
                ),
            ),
        ],
    );

    column![material_group, surfaces_group].spacing(16).width(Length::Fill).into()
}
