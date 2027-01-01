use iced::border::Radius;
use iced::widget::container;
use iced::{Background, Border, Color, Degrees, Gradient, Theme, gradient};

use crate::app::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassicThemeChrome {
    WindowsXpLight,
    WindowsXpDark,
    WindowsXpClassicLight,
    WindowsXpClassicDark,
    Windows7Light,
    Windows7Dark,
    Windows7GlassLight,
    Windows7GlassDark,
    Qq2009Light,
    Qq2009Dark,
    WechatLight,
    WechatDark,
    CrossfireLight,
    CrossfireDark,
    QqSpeedLight,
    QqSpeedDark,
    NeedForSpeedLight,
    NeedForSpeedDark,
    AvaWarfareLight,
    AvaWarfareDark,
    HonorOfKingsLight,
    HonorOfKingsDark,
    Dota1AncientsLight,
    Dota1AncientsDark,
    Dota2MapLight,
    Dota2MapDark,
    QqXuanwuLight,
    AuditionLight,
    QqXuanwuDark,
    AuditionDark,
    CounterStrikeLight,
    CounterStrikeDark,
    TtplayerClassicLight,
    TtplayerClassicDark,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ClassicTaskbarSpec {
    pub(crate) theme_name: &'static str,
    pub(crate) bar_text: Color,
    pub(crate) bar_stops: [Color; 5],
    pub(crate) bar_border: Color,
    pub(crate) start_text: Color,
    pub(crate) start_stops: [Color; 4],
    pub(crate) start_border: Color,
    pub(crate) start_right_radius: f32,
    pub(crate) tray_text: Color,
    pub(crate) tray_stops: [Color; 4],
    pub(crate) tray_border: Color,
    pub(crate) theme_bg: Color,
    pub(crate) theme_primary: Color,
    pub(crate) show_desktop_peek: Option<(Color, Color, Color)>,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

pub(crate) fn is_panoramic_theme_id(id: &str) -> bool {
    matches!(
        id,
        desktop_theme::WINDOWS_XP_BLISS_THEME_ID
            | desktop_theme::WINDOWS_XP_BLISS_DARK_THEME_ID
            | desktop_theme::WINDOWS_XP_CLASSIC_THEME_ID
            | desktop_theme::WINDOWS_XP_CLASSIC_DARK_THEME_ID
            | desktop_theme::WINDOWS_7_AERO_THEME_ID
            | desktop_theme::WINDOWS_7_AERO_DARK_THEME_ID
            | desktop_theme::WINDOWS_7_GLASS_THEME_ID
            | desktop_theme::WINDOWS_7_GLASS_DARK_THEME_ID
            | desktop_theme::QQ_2009_THEME_ID
            | desktop_theme::QQ_2009_DARK_THEME_ID
            | desktop_theme::WECHAT_THEME_ID
            | desktop_theme::WECHAT_DARK_THEME_ID
            | desktop_theme::CROSSFIRE_THEME_ID
            | desktop_theme::CROSSFIRE_DARK_THEME_ID
            | desktop_theme::QQ_SPEED_THEME_ID
            | desktop_theme::QQ_SPEED_DARK_THEME_ID
            | desktop_theme::NEED_FOR_SPEED_THEME_ID
            | desktop_theme::NEED_FOR_SPEED_DARK_THEME_ID
            | desktop_theme::AVA_WARFARE_THEME_ID
            | desktop_theme::AVA_WARFARE_DARK_THEME_ID
            | "fei-penta"
            | "fei-penta-dark"
            | desktop_theme::HONOR_OF_KINGS_THEME_ID
            | desktop_theme::HONOR_OF_KINGS_DARK_THEME_ID
            | desktop_theme::DOTA1_ANCIENTS_THEME_ID
            | desktop_theme::DOTA1_ANCIENTS_DARK_THEME_ID
            | desktop_theme::DOTA2_MAP_THEME_ID
            | desktop_theme::DOTA2_MAP_DARK_THEME_ID
            | desktop_theme::QQ_XUANWU_THEME_ID
            | desktop_theme::AUDITION_THEME_ID
            | desktop_theme::QQ_XUANWU_DARK_THEME_ID
            | desktop_theme::AUDITION_DARK_THEME_ID
            | desktop_theme::COUNTER_STRIKE_THEME_ID
            | desktop_theme::COUNTER_STRIKE_DARK_THEME_ID
            | desktop_theme::TTPLAYER_CLASSIC_THEME_ID
            | desktop_theme::TTPLAYER_CLASSIC_DARK_THEME_ID
    )
}

pub(crate) fn classic_theme_chrome(app: &App) -> Option<ClassicThemeChrome> {
    let is_dark = app.appearance.app_theme.extended_palette().is_dark;
    let allow_transparency =
        app.appearance.visual_quality_mode != config_ui::VisualQualityMode::ReducedTransparency;
    use ClassicThemeChrome::*;
    match (app.appearance.active_custom_theme_id.as_deref(), is_dark) {
        (Some(desktop_theme::WINDOWS_XP_BLISS_THEME_ID), false) => Some(WindowsXpLight),
        (Some(desktop_theme::WINDOWS_XP_BLISS_DARK_THEME_ID), true) => Some(WindowsXpDark),
        (Some(desktop_theme::WINDOWS_XP_CLASSIC_THEME_ID), false) => Some(WindowsXpClassicLight),
        (Some(desktop_theme::WINDOWS_XP_CLASSIC_DARK_THEME_ID), true) => Some(WindowsXpClassicDark),
        (Some(desktop_theme::WINDOWS_7_AERO_THEME_ID), false) => Some(Windows7Light),
        (Some(desktop_theme::WINDOWS_7_AERO_DARK_THEME_ID), true) => Some(Windows7Dark),
        (Some(desktop_theme::WINDOWS_7_GLASS_THEME_ID), false) if allow_transparency => {
            Some(Windows7GlassLight)
        }
        (Some(desktop_theme::WINDOWS_7_GLASS_DARK_THEME_ID), true) if allow_transparency => {
            Some(Windows7GlassDark)
        }
        (Some(desktop_theme::QQ_2009_THEME_ID), false) => Some(Qq2009Light),
        (Some(desktop_theme::QQ_2009_DARK_THEME_ID), true) => Some(Qq2009Dark),
        (Some(desktop_theme::WECHAT_THEME_ID), false) => Some(WechatLight),
        (Some(desktop_theme::WECHAT_DARK_THEME_ID), true) => Some(WechatDark),
        (Some(desktop_theme::CROSSFIRE_THEME_ID), false) => Some(CrossfireLight),
        (Some(desktop_theme::CROSSFIRE_DARK_THEME_ID), true) => Some(CrossfireDark),
        (Some(desktop_theme::QQ_SPEED_THEME_ID), false) => Some(QqSpeedLight),
        (Some(desktop_theme::QQ_SPEED_DARK_THEME_ID), true) => Some(QqSpeedDark),
        (Some(desktop_theme::NEED_FOR_SPEED_THEME_ID), false) => Some(NeedForSpeedLight),
        (Some(desktop_theme::NEED_FOR_SPEED_DARK_THEME_ID), true) => Some(NeedForSpeedDark),
        (Some(desktop_theme::AVA_WARFARE_THEME_ID), false) => Some(AvaWarfareLight),
        (Some(desktop_theme::AVA_WARFARE_DARK_THEME_ID), true) => Some(AvaWarfareDark),
        (Some(desktop_theme::HONOR_OF_KINGS_THEME_ID | "fei-penta"), false) => Some(HonorOfKingsLight),
        (Some(desktop_theme::HONOR_OF_KINGS_DARK_THEME_ID | "fei-penta-dark"), true) => Some(HonorOfKingsDark),
        (Some(desktop_theme::DOTA1_ANCIENTS_THEME_ID), false) => Some(Dota1AncientsLight),
        (Some(desktop_theme::DOTA1_ANCIENTS_DARK_THEME_ID), true) => Some(Dota1AncientsDark),
        (Some(desktop_theme::DOTA2_MAP_THEME_ID), false) => Some(Dota2MapLight),
        (Some(desktop_theme::DOTA2_MAP_DARK_THEME_ID), true) => Some(Dota2MapDark),
        (Some(desktop_theme::QQ_XUANWU_THEME_ID), false) => Some(QqXuanwuLight),
        (Some(desktop_theme::AUDITION_THEME_ID), false) => Some(AuditionLight),
        (Some(desktop_theme::QQ_XUANWU_DARK_THEME_ID), true) => Some(QqXuanwuDark),
        (Some(desktop_theme::AUDITION_DARK_THEME_ID), true) => Some(AuditionDark),
        (Some(desktop_theme::COUNTER_STRIKE_THEME_ID), false) => Some(CounterStrikeLight),
        (Some(desktop_theme::COUNTER_STRIKE_DARK_THEME_ID), true) => Some(CounterStrikeDark),
        (Some(desktop_theme::TTPLAYER_CLASSIC_THEME_ID), false) => Some(TtplayerClassicLight),
        (Some(desktop_theme::TTPLAYER_CLASSIC_DARK_THEME_ID), true) => Some(TtplayerClassicDark),
        _ => None,
    }
}

impl ClassicThemeChrome {
    pub(crate) fn is_windows_7_glass(self) -> bool {
        matches!(self, Self::Windows7GlassLight | Self::Windows7GlassDark)
    }

    pub(crate) fn is_dark(self) -> bool {
        use ClassicThemeChrome::*;
        matches!(
            self,
            WindowsXpDark
                | WindowsXpClassicDark
                | Windows7Dark
                | Windows7GlassDark
                | Qq2009Dark
                | WechatDark
                | CrossfireDark
                | QqSpeedDark
                | NeedForSpeedDark
                | AvaWarfareDark
                | HonorOfKingsDark
                | Dota1AncientsDark
                | Dota2MapDark
                | QqXuanwuDark
                | AuditionDark
                | CounterStrikeDark
                | TtplayerClassicDark
        )
    }

    pub(crate) fn chat_veil_rgb(self) -> (u8, u8, u8) {
        use ClassicThemeChrome::*;
        match self {
            Windows7GlassLight => (0xfb, 0xfc, 0xfb),
            Windows7GlassDark => (0x19, 0x1c, 0x1b),
            WindowsXpClassicLight => (255, 255, 255),
            WindowsXpClassicDark => (0x1c, 0x1e, 0x22),
            Qq2009Light => (0xf7, 0xfc, 0xff),
            Qq2009Dark => (0x0b, 0x1a, 0x2e),
            WechatLight => (0xf5, 0xf5, 0xf5),
            WechatDark => (0x11, 0x11, 0x11),
            CrossfireLight => (0xfb, 0xf8, 0xf3),
            CrossfireDark => (0x12, 0x14, 0x1a),
            HonorOfKingsLight => (0xfc, 0xfa, 0xf4),
            HonorOfKingsDark => (0x0c, 0x11, 0x22),
            Dota1AncientsLight | AvaWarfareLight => (0xf6, 0xfa, 0xf4),
            AvaWarfareDark => (0x11, 0x19, 0x16),
            Dota1AncientsDark => (0x0a, 0x13, 0x20),
            Dota2MapLight => (0xf8, 0xf9, 0xf5),
            Dota2MapDark => (0x10, 0x13, 0x17),
            QqXuanwuLight => (0xff, 0xf6, 0xfb),
            AuditionLight => (0xea, 0xfa, 0xff),
            QqXuanwuDark => (0x14, 0x0b, 0x20),
            AuditionDark => (0x08, 0x0f, 0x25),
            CounterStrikeLight => (0xf8, 0xf5, 0xec),
            CounterStrikeDark => (0x16, 0x1b, 0x12),
            _ if self.is_dark() => (0x09, 0x13, 0x24),
            _ => (0xf6, 0xfa, 0xff),
        }
    }

    pub(crate) fn titlebar_style(self) -> container::Style {
        use ClassicThemeChrome::*;
        let glass_stops;
        let (text_color, border_color, degrees, stops): (Color, Color, f32, &[(f32, Color)]) =
            match self {
                WindowsXpLight => (
                    Color::WHITE,
                    rgb(0x00, 0x2e, 0x8a),
                    180.0,
                    &[
                        (0.0, rgb(0x4a, 0x9c, 0xff)),
                        (0.14, rgb(0x2b, 0x76, 0xee)),
                        (0.50, rgb(0x0a, 0x5b, 0xe2)),
                        (0.88, rgb(0x00, 0x47, 0xc8)),
                        (1.0, rgb(0x00, 0x32, 0x99)),
                    ],
                ),
                WindowsXpDark => (
                    rgb(0xed, 0xf2, 0xfa),
                    rgb(0x1d, 0x31, 0x56),
                    180.0,
                    &[
                        (0.0, rgb(0x2e, 0x4b, 0x7e)),
                        (0.14, rgb(0x1b, 0x2f, 0x56)),
                        (0.50, rgb(0x10, 0x1e, 0x38)),
                        (0.88, rgb(0x0a, 0x14, 0x26)),
                        (1.0, rgb(0x07, 0x0e, 0x1c)),
                    ],
                ),
                WindowsXpClassicLight => (
                    Color::WHITE,
                    rgb(0x40, 0x40, 0x40),
                    90.0,
                    &[(0.0, rgb(0x58, 0x58, 0x58)), (1.0, rgb(0x76, 0x76, 0x76))],
                ),
                WindowsXpClassicDark => (
                    rgb(0xec, 0xea, 0xe4),
                    rgb(0x4a, 0x50, 0x5c),
                    180.0,
                    &[
                        (0.0, rgb(0x36, 0x39, 0x41)),
                        (0.45, rgb(0x2a, 0x2d, 0x34)),
                        (1.0, rgb(0x21, 0x24, 0x2a)),
                    ],
                ),
                Windows7GlassLight | Windows7GlassDark => {
                    let palette = self.titlebar_theme().palette();
                    let tint = palette.background;
                    glass_stops = [
                        (0.0, Color::WHITE.scale_alpha(0.58)),
                        (0.07, tint.scale_alpha(0.36)),
                        (0.48, tint.scale_alpha(0.22)),
                        (0.52, tint.scale_alpha(0.10)),
                        (1.0, tint.scale_alpha(0.24)),
                    ];
                    (palette.text, rgb(0x0a, 0x37, 0x59).scale_alpha(0.48), 180.0, &glass_stops)
                }
                Windows7Light => (
                    rgb(0x0a, 0x22, 0x40),
                    rgb(0x5a, 0x9c, 0xd4),
                    180.0,
                    &[
                        (0.0, rgb(0xd4, 0xee, 0xff)),
                        (0.47, rgb(0x9a, 0xd2, 0xfc)),
                        (0.50, rgb(0x76, 0xbc, 0xf5)),
                        (0.88, rgb(0x94, 0xce, 0xfa)),
                        (1.0, rgb(0xb4, 0xe0, 0xfd)),
                    ],
                ),
                Windows7Dark => (
                    rgb(0xed, 0xf4, 0xfc),
                    rgb(0x3a, 0x64, 0x96),
                    180.0,
                    &[
                        (0.0, rgb(0x32, 0x54, 0x82)),
                        (0.47, rgb(0x1f, 0x39, 0x5e)),
                        (0.50, rgb(0x12, 0x24, 0x3f)),
                        (0.88, rgb(0x18, 0x30, 0x52)),
                        (1.0, rgb(0x20, 0x3e, 0x66)),
                    ],
                ),
                Qq2009Light => (
                    Color::WHITE,
                    rgb(0x0c, 0x6d, 0xc2),
                    180.0,
                    &[
                        (0.0, rgb(0x74, 0xd6, 0xff)),
                        (0.45, rgb(0x34, 0xb0, 0xfb)),
                        (0.49, rgb(0x14, 0x8d, 0xe8)),
                        (0.86, rgb(0x18, 0x97, 0xee)),
                        (1.0, rgb(0x33, 0xb1, 0xf9)),
                    ],
                ),
                Qq2009Dark => (
                    rgb(0xec, 0xf5, 0xff),
                    rgb(0x2a, 0x65, 0x9c),
                    180.0,
                    &[
                        (0.0, rgb(0x24, 0x5a, 0x91)),
                        (0.46, rgb(0x16, 0x3d, 0x68)),
                        (0.50, rgb(0x0d, 0x28, 0x48)),
                        (0.88, rgb(0x12, 0x34, 0x5a)),
                        (1.0, rgb(0x1a, 0x44, 0x73)),
                    ],
                ),
                WechatLight => (
                    rgb(0x19, 0x19, 0x19),
                    rgb(0xdc, 0xdc, 0xdc),
                    180.0,
                    &[
                        (0.0, rgb(0xf2, 0xf2, 0xf2)),
                        (0.50, rgb(0xed, 0xed, 0xed)),
                        (1.0, rgb(0xe8, 0xe8, 0xe8)),
                    ],
                ),
                WechatDark => (
                    rgb(0xe8, 0xe8, 0xe8),
                    rgb(0x2b, 0x2b, 0x2b),
                    180.0,
                    &[
                        (0.0, rgb(0x1f, 0x1f, 0x1f)),
                        (0.50, rgb(0x19, 0x19, 0x19)),
                        (1.0, rgb(0x16, 0x16, 0x16)),
                    ],
                ),
                CrossfireLight => (
                    Color::WHITE,
                    rgb(0x7a, 0x35, 0x12),
                    180.0,
                    &[
                        (0.0, rgb(0x58, 0x4b, 0x40)),
                        (0.42, rgb(0x3e, 0x34, 0x2c)),
                        (0.52, rgb(0x2f, 0x27, 0x21)),
                        (1.0, rgb(0x23, 0x1d, 0x18)),
                    ],
                ),
                CrossfireDark => (
                    rgb(0xf5, 0xed, 0xe2),
                    rgb(0x6e, 0x3d, 0x18),
                    180.0,
                    &[
                        (0.0, rgb(0x33, 0x2c, 0x26)),
                        (0.45, rgb(0x21, 0x1d, 0x1a)),
                        (0.55, rgb(0x17, 0x15, 0x14)),
                        (1.0, rgb(0x10, 0x0f, 0x0e)),
                    ],
                ),
                QqSpeedLight => (
                    Color::WHITE,
                    rgb(0x00, 0x52, 0xc2),
                    180.0,
                    &[
                        (0.0, rgb(0x38, 0xc8, 0xff)),
                        (0.28, rgb(0x18, 0x98, 0xf5)),
                        (0.66, rgb(0x05, 0x74, 0xe6)),
                        (1.0, rgb(0x00, 0x58, 0xc8)),
                    ],
                ),
                QqSpeedDark => (
                    rgb(0xec, 0xf4, 0xff),
                    rgb(0x24, 0x56, 0xa8),
                    180.0,
                    &[
                        (0.0, rgb(0x1b, 0x3e, 0x7d)),
                        (0.35, rgb(0x12, 0x29, 0x59)),
                        (0.75, rgb(0x0b, 0x19, 0x3b)),
                        (1.0, rgb(0x07, 0x11, 0x29)),
                    ],
                ),
                NeedForSpeedLight => (
                    Color::WHITE,
                    rgb(0x1e, 0x2c, 0x40),
                    180.0,
                    &[
                        (0.0, rgb(0x46, 0x5a, 0x75)),
                        (0.46, rgb(0x2f, 0x3f, 0x56)),
                        (0.54, rgb(0x22, 0x2f, 0x42)),
                        (1.0, rgb(0x19, 0x24, 0x34)),
                    ],
                ),
                NeedForSpeedDark => (
                    rgb(0xee, 0xf2, 0xf8),
                    rgb(0x3a, 0x4b, 0x66),
                    180.0,
                    &[
                        (0.0, rgb(0x24, 0x31, 0x47)),
                        (0.45, rgb(0x16, 0x1f, 0x30)),
                        (0.55, rgb(0x0e, 0x15, 0x22)),
                        (1.0, rgb(0x09, 0x0e, 0x17)),
                    ],
                ),
                AvaWarfareLight => (
                    Color::WHITE,
                    rgb(0x27, 0x3b, 0x2d),
                    180.0,
                    &[
                        (0.0, rgb(0x55, 0x6e, 0x5a)),
                        (0.46, rgb(0x3f, 0x54, 0x43)),
                        (0.54, rgb(0x32, 0x44, 0x36)),
                        (1.0, rgb(0x27, 0x36, 0x2a)),
                    ],
                ),
                AvaWarfareDark => (
                    rgb(0xe7, 0xf0, 0xea),
                    rgb(0x2c, 0x4d, 0x39),
                    180.0,
                    &[
                        (0.0, rgb(0x24, 0x38, 0x2e)),
                        (0.46, rgb(0x17, 0x26, 0x1f)),
                        (0.54, rgb(0x10, 0x1c, 0x16)),
                        (1.0, rgb(0x0b, 0x13, 0x0f)),
                    ],
                ),
                HonorOfKingsLight => (
                    Color::WHITE,
                    rgb(0x8c, 0x69, 0x22),
                    180.0,
                    &[
                        (0.0, rgb(0x28, 0x86, 0x99)),
                        (0.32, rgb(0x1d, 0x6e, 0x82)),
                        (0.72, rgb(0x15, 0x57, 0x6b)),
                        (1.0, rgb(0x10, 0x45, 0x57)),
                    ],
                ),
                HonorOfKingsDark => (
                    rgb(0xf5, 0xef, 0xe2),
                    rgb(0x7a, 0x5e, 0x28),
                    180.0,
                    &[
                        (0.0, rgb(0x29, 0x24, 0x52)),
                        (0.45, rgb(0x1b, 0x19, 0x3b)),
                        (0.55, rgb(0x12, 0x13, 0x2b)),
                        (1.0, rgb(0x0c, 0x0d, 0x20)),
                    ],
                ),
                Dota1AncientsLight => (
                    Color::WHITE,
                    rgb(0x6e, 0x57, 0x20),
                    180.0,
                    &[
                        (0.0, rgb(0x47, 0x7a, 0x44)),
                        (0.45, rgb(0x33, 0x5e, 0x31)),
                        (0.55, rgb(0x28, 0x4d, 0x27)),
                        (1.0, rgb(0x1f, 0x3d, 0x1e)),
                    ],
                ),
                Dota1AncientsDark => (
                    rgb(0xe7, 0xf1, 0xfa),
                    rgb(0x2c, 0x58, 0x82),
                    180.0,
                    &[
                        (0.0, rgb(0x21, 0x3d, 0x5c)),
                        (0.45, rgb(0x15, 0x29, 0x40)),
                        (0.55, rgb(0x0e, 0x1d, 0x30)),
                        (1.0, rgb(0x0a, 0x14, 0x22)),
                    ],
                ),
                Dota2MapLight => (
                    Color::WHITE,
                    rgb(0x5c, 0x28, 0x1f),
                    180.0,
                    &[
                        (0.0, rgb(0x4c, 0x59, 0x54)),
                        (0.45, rgb(0x37, 0x42, 0x3e)),
                        (0.55, rgb(0x2b, 0x34, 0x31)),
                        (1.0, rgb(0x21, 0x28, 0x26)),
                    ],
                ),
                Dota2MapDark => (
                    rgb(0xec, 0xef, 0xf2),
                    rgb(0x66, 0x2b, 0x22),
                    180.0,
                    &[
                        (0.0, rgb(0x33, 0x24, 0x22)),
                        (0.45, rgb(0x22, 0x19, 0x19)),
                        (0.55, rgb(0x17, 0x13, 0x14)),
                        (1.0, rgb(0x10, 0x0e, 0x10)),
                    ],
                ),
                QqXuanwuLight => (
                    Color::WHITE,
                    rgb(0xa3, 0x22, 0x6b),
                    180.0,
                    &[
                        (0.0, rgb(0xf2, 0x66, 0xb3)),
                        (0.32, rgb(0xd9, 0x41, 0x97)),
                        (0.72, rgb(0xbd, 0x2b, 0x80)),
                        (1.0, rgb(0xa3, 0x1f, 0x6c)),
                    ],
                ),
                AuditionLight => (
                    Color::WHITE,
                    rgb(0x00, 0x49, 0x61),
                    180.0,
                    &[
                        (0.0, rgb(0x00, 0x8b, 0xa1)),
                        (0.32, rgb(0x00, 0x79, 0x92)),
                        (0.72, rgb(0x00, 0x66, 0x80)),
                        (1.0, rgb(0x00, 0x49, 0x61)),
                    ],
                ),
                QqXuanwuDark => (
                    rgb(0xfb, 0xee, 0xff),
                    rgb(0x75, 0x36, 0x96),
                    180.0,
                    &[
                        (0.0, rgb(0x4a, 0x21, 0x6e)),
                        (0.38, rgb(0x33, 0x16, 0x4f)),
                        (0.76, rgb(0x21, 0x0e, 0x36)),
                        (1.0, rgb(0x16, 0x09, 0x26)),
                    ],
                ),
                AuditionDark => (
                    rgb(0xea, 0xfa, 0xff),
                    rgb(0x29, 0xd7, 0xf4),
                    180.0,
                    &[
                        (0.0, rgb(0x25, 0x45, 0x82)),
                        (0.38, rgb(0x15, 0x2e, 0x60)),
                        (0.76, rgb(0x10, 0x1f, 0x45)),
                        (1.0, rgb(0x06, 0x0e, 0x25)),
                    ],
                ),
                CounterStrikeLight => (
                    Color::WHITE,
                    rgb(0x2f, 0x38, 0x24),
                    180.0,
                    &[
                        (0.0, rgb(0x63, 0x73, 0x4d)),
                        (0.48, rgb(0x4e, 0x5c, 0x3c)),
                        (0.54, rgb(0x42, 0x4e, 0x32)),
                        (1.0, rgb(0x36, 0x40, 0x28)),
                    ],
                ),
                CounterStrikeDark => (
                    rgb(0xf5, 0xe8, 0xc8),
                    rgb(0x4c, 0x58, 0x44),
                    180.0,
                    &[
                        (0.0, rgb(0x3c, 0x46, 0x34)),
                        (0.48, rgb(0x2b, 0x33, 0x25)),
                        (0.54, rgb(0x21, 0x27, 0x1c)),
                        (1.0, rgb(0x18, 0x1d, 0x14)),
                    ],
                ),
                TtplayerClassicLight => (
                    Color::WHITE,
                    rgb(0x12, 0x58, 0x9c),
                    180.0,
                    &[
                        (0.0, rgb(0x4a, 0x9e, 0xe8)),
                        (0.38, rgb(0x26, 0x7e, 0xd1)),
                        (0.72, rgb(0x16, 0x67, 0xb8)),
                        (1.0, rgb(0x0f, 0x54, 0x9c)),
                    ],
                ),
                TtplayerClassicDark => (
                    rgb(0xe8, 0xf2, 0xfc),
                    rgb(0x24, 0x52, 0x73),
                    180.0,
                    &[
                        (0.0, rgb(0x21, 0x3b, 0x59)),
                        (0.45, rgb(0x15, 0x27, 0x3d)),
                        (0.55, rgb(0x0f, 0x1c, 0x2e)),
                        (1.0, rgb(0x0a, 0x13, 0x20)),
                    ],
                ),
            };

        let mut linear = gradient::Linear::new(Degrees(degrees));
        for &(offset, color) in stops {
            linear = linear.add_stop(offset, color);
        }
        container::Style {
            text_color: Some(text_color),
            background: Some(Background::Gradient(Gradient::Linear(linear))),
            border: Border {
                width: 1.0,
                color: border_color,
                radius: if self.is_windows_7_glass() {
                    Radius::default().top(6.0)
                } else {
                    0.0.into()
                },
            },
            ..Default::default()
        }
    }

    pub(crate) fn titlebar_theme(self) -> Theme {
        use ClassicThemeChrome::*;
        let (name, bg, text, primary, success, warning, danger) = match self {
            WindowsXpLight => (
                "Windows XP Luna Titlebar",
                rgb(0x00, 0x54, 0xe3),
                Color::WHITE,
                rgb(0x38, 0x8e, 0x2c),
                rgb(0x4c, 0xc2, 0x42),
                rgb(0xff, 0xc7, 0x3c),
                rgb(0xff, 0x6e, 0x52),
            ),
            WindowsXpDark => (
                "Windows XP Royale Noir Titlebar",
                rgb(0x10, 0x1e, 0x38),
                rgb(0xed, 0xf2, 0xfa),
                rgb(0x2e, 0x74, 0xe6),
                rgb(0x4d, 0xb8, 0x62),
                rgb(0xe8, 0xa8, 0x49),
                rgb(0xeb, 0x65, 0x55),
            ),
            WindowsXpClassicLight => (
                "Windows XP Classic Titlebar",
                rgb(0x66, 0x66, 0x66),
                Color::WHITE,
                rgb(0x0a, 0x24, 0x6a),
                rgb(0x1e, 0x6b, 0x34),
                rgb(0x9c, 0x57, 0x00),
                rgb(0xa8, 0x1c, 0x1c),
            ),
            WindowsXpClassicDark => (
                "Windows XP Classic Dark Titlebar",
                rgb(0x28, 0x2b, 0x32),
                rgb(0xec, 0xea, 0xe4),
                rgb(0x74, 0x8c, 0xa8),
                rgb(0x4d, 0xb8, 0x6a),
                rgb(0xe6, 0xa8, 0x45),
                rgb(0xe8, 0x64, 0x58),
            ),
            Windows7Light => (
                "Windows 7 Aero Titlebar",
                rgb(0xd2, 0xeb, 0xff),
                rgb(0x0a, 0x22, 0x40),
                rgb(0x00, 0x67, 0xc0),
                rgb(0x1f, 0x8a, 0x52),
                rgb(0xc9, 0x7b, 0x16),
                rgb(0xcc, 0x36, 0x2b),
            ),
            Windows7Dark => (
                "Windows 7 Dark Aero Titlebar",
                rgb(0x12, 0x24, 0x3f),
                rgb(0xed, 0xf4, 0xfc),
                rgb(0x2c, 0x84, 0xe8),
                rgb(0x38, 0xb8, 0x78),
                rgb(0xe8, 0xaa, 0x46),
                rgb(0xe8, 0x5d, 0x50),
            ),
            Windows7GlassLight => (
                "Windows 7 Glass Titlebar",
                rgb(0x94, 0xe8, 0xf5),
                rgb(0x0a, 0x24, 0x38),
                rgb(0x10, 0x5b, 0x85),
                rgb(0x1f, 0x8a, 0x52),
                rgb(0xc9, 0x7b, 0x16),
                rgb(0xcc, 0x36, 0x2b),
            ),
            Windows7GlassDark => (
                "Windows 7 Dark Glass Titlebar",
                rgb(0x0c, 0x35, 0x59),
                rgb(0xf3, 0xf5, 0xf4),
                rgb(0x9d, 0xdc, 0xfa),
                rgb(0x38, 0xb8, 0x78),
                rgb(0xe8, 0xaa, 0x46),
                rgb(0xe8, 0x5d, 0x50),
            ),
            Qq2009Light => (
                "QQ 2009 Header",
                rgb(0x15, 0x8e, 0xe8),
                Color::WHITE,
                rgb(0x0f, 0x7c, 0xd6),
                rgb(0x23, 0x9e, 0x5c),
                rgb(0xff, 0xc8, 0x4a),
                rgb(0xff, 0x6e, 0x5c),
            ),
            Qq2009Dark => (
                "QQ 2009 Dark Header",
                rgb(0x0d, 0x28, 0x48),
                rgb(0xec, 0xf5, 0xff),
                rgb(0x26, 0x94, 0xeb),
                rgb(0x3e, 0xc4, 0x7c),
                rgb(0xf0, 0xb3, 0x42),
                rgb(0xed, 0x63, 0x55),
            ),
            WechatLight => (
                "WeChat Desktop Header",
                rgb(0xed, 0xed, 0xed),
                rgb(0x19, 0x19, 0x19),
                rgb(0x07, 0xc1, 0x60),
                rgb(0x07, 0xc1, 0x60),
                rgb(0xd9, 0x82, 0x18),
                rgb(0xfa, 0x51, 0x51),
            ),
            WechatDark => (
                "WeChat Dark Header",
                rgb(0x19, 0x19, 0x19),
                rgb(0xe8, 0xe8, 0xe8),
                rgb(0x07, 0xc1, 0x60),
                rgb(0x07, 0xc1, 0x60),
                rgb(0xf0, 0xa8, 0x38),
                rgb(0xfa, 0x51, 0x51),
            ),
            CrossfireLight => (
                "CrossFire Tactical Titlebar",
                rgb(0x2f, 0x27, 0x21),
                Color::WHITE,
                rgb(0xe8, 0x73, 0x20),
                rgb(0x45, 0xbd, 0x6e),
                rgb(0xf2, 0xac, 0x38),
                rgb(0xf0, 0x58, 0x48),
            ),
            CrossfireDark => (
                "CrossFire Night Tactical Titlebar",
                rgb(0x17, 0x15, 0x14),
                rgb(0xf5, 0xed, 0xe2),
                rgb(0xf0, 0x7c, 0x28),
                rgb(0x45, 0xbd, 0x6e),
                rgb(0xf2, 0xac, 0x38),
                rgb(0xf0, 0x58, 0x48),
            ),
            QqSpeedLight => (
                "QQ Speed Nitro Titlebar",
                rgb(0x05, 0x74, 0xe6),
                Color::WHITE,
                rgb(0x2e, 0xd6, 0xff),
                rgb(0x38, 0xcc, 0x88),
                rgb(0xff, 0xc8, 0x4a),
                rgb(0xff, 0x6e, 0x5c),
            ),
            QqSpeedDark => (
                "QQ Speed Night Nitro Titlebar",
                rgb(0x0b, 0x19, 0x3b),
                rgb(0xec, 0xf4, 0xff),
                rgb(0x2e, 0xa4, 0xff),
                rgb(0x38, 0xcc, 0x88),
                rgb(0xf2, 0xae, 0x3d),
                rgb(0xf2, 0x5a, 0x64),
            ),
            NeedForSpeedLight => (
                "Need for Speed Pursuit Titlebar",
                rgb(0x22, 0x2f, 0x42),
                Color::WHITE,
                rgb(0xeb, 0x5b, 0x1c),
                rgb(0x36, 0xc4, 0x86),
                rgb(0xf5, 0xb2, 0x38),
                rgb(0xf2, 0x50, 0x49),
            ),
            NeedForSpeedDark => (
                "Need for Speed Underground Titlebar",
                rgb(0x0e, 0x15, 0x22),
                rgb(0xee, 0xf2, 0xf8),
                rgb(0xff, 0x6a, 0x2b),
                rgb(0x32, 0xc9, 0x8a),
                rgb(0xf5, 0xb2, 0x38),
                rgb(0xf2, 0x50, 0x49),
            ),
            AvaWarfareLight => (
                "A.V.A Command Titlebar",
                rgb(0x32, 0x44, 0x36),
                Color::WHITE,
                rgb(0x6c, 0xa6, 0x7c),
                rgb(0x48, 0xc7, 0x78),
                rgb(0xe3, 0xa8, 0x42),
                rgb(0xe8, 0x5a, 0x4f),
            ),
            AvaWarfareDark => (
                "A.V.A Night Recon Titlebar",
                rgb(0x10, 0x1c, 0x16),
                rgb(0xe7, 0xf0, 0xea),
                rgb(0x52, 0xb8, 0x74),
                rgb(0x48, 0xc7, 0x78),
                rgb(0xe3, 0xa8, 0x42),
                rgb(0xe8, 0x5a, 0x4f),
            ),
            HonorOfKingsLight => (
                "Honor of Kings Canyon Titlebar",
                rgb(0x15, 0x57, 0x6b),
                Color::WHITE,
                rgb(0xe6, 0xb0, 0x4c),
                rgb(0x38, 0xc7, 0x96),
                rgb(0xf2, 0xb6, 0x48),
                rgb(0xff, 0x6e, 0x5c),
            ),
            HonorOfKingsDark => (
                "Honor of Kings Overlord Titlebar",
                rgb(0x12, 0x13, 0x2b),
                rgb(0xf5, 0xef, 0xe2),
                rgb(0xe6, 0xb0, 0x4c),
                rgb(0x38, 0xc7, 0x96),
                rgb(0xf2, 0xb6, 0x48),
                rgb(0xed, 0x5e, 0x58),
            ),
            Dota1AncientsLight => (
                "DotA Sentinel Titlebar",
                rgb(0x28, 0x4d, 0x27),
                Color::WHITE,
                rgb(0xd9, 0xa8, 0x41),
                rgb(0x4c, 0xc2, 0x58),
                rgb(0xf0, 0xb6, 0x46),
                rgb(0xff, 0x6e, 0x52),
            ),
            Dota1AncientsDark => (
                "DotA Frozen Throne Titlebar",
                rgb(0x0e, 0x1d, 0x30),
                rgb(0xe7, 0xf1, 0xfa),
                rgb(0x42, 0xa8, 0xf5),
                rgb(0x45, 0xbf, 0x72),
                rgb(0xe6, 0xab, 0x42),
                rgb(0xeb, 0x5a, 0x50),
            ),
            Dota2MapLight => (
                "Dota 2 Radiant Titlebar",
                rgb(0x2b, 0x34, 0x31),
                Color::WHITE,
                rgb(0xd9, 0x4e, 0x34),
                rgb(0x42, 0xbf, 0x74),
                rgb(0xed, 0xa8, 0x3e),
                rgb(0xf2, 0x55, 0x49),
            ),
            Dota2MapDark => (
                "Dota 2 Dire Titlebar",
                rgb(0x17, 0x13, 0x14),
                rgb(0xec, 0xef, 0xf2),
                rgb(0xeb, 0x53, 0x38),
                rgb(0x42, 0xbf, 0x74),
                rgb(0xed, 0xa8, 0x3e),
                rgb(0xf2, 0x55, 0x49),
            ),
            QqXuanwuLight => (
                "QQ Dance Sakura Titlebar",
                rgb(0xbd, 0x2b, 0x80),
                Color::WHITE,
                rgb(0xff, 0x85, 0xc8),
                rgb(0x3c, 0xc9, 0x92),
                rgb(0xff, 0xc8, 0x4a),
                rgb(0xff, 0x6e, 0x7a),
            ),
            AuditionLight => (
                "Audition Rooftop Titlebar",
                rgb(0x00, 0x66, 0x80),
                Color::WHITE,
                rgb(0xff, 0xa3, 0x3b),
                rgb(0x3c, 0xc9, 0x92),
                rgb(0xff, 0xc8, 0x4a),
                rgb(0xff, 0x6e, 0x7a),
            ),
            QqXuanwuDark => (
                "QQ Dance Neon Titlebar",
                rgb(0x21, 0x0e, 0x36),
                rgb(0xfb, 0xee, 0xff),
                rgb(0xf2, 0x64, 0xb6),
                rgb(0x3c, 0xc9, 0x92),
                rgb(0xf2, 0xb2, 0x49),
                rgb(0xf5, 0x58, 0x7a),
            ),
            AuditionDark => (
                "Audition Midnight Titlebar",
                rgb(0x10, 0x1f, 0x45),
                rgb(0xea, 0xfa, 0xff),
                rgb(0x55, 0xea, 0xff),
                rgb(0x3c, 0xc9, 0x92),
                rgb(0xf2, 0xb2, 0x49),
                rgb(0xf5, 0x58, 0x7a),
            ),
            CounterStrikeLight => (
                "Counter-Strike VGUI Titlebar",
                rgb(0x42, 0x4e, 0x32),
                Color::WHITE,
                rgb(0xf2, 0xa9, 0x22),
                rgb(0x4e, 0xc2, 0x6a),
                rgb(0xf5, 0xb5, 0x36),
                rgb(0xff, 0x6e, 0x52),
            ),
            CounterStrikeDark => (
                "Counter-Strike Dark VGUI Titlebar",
                rgb(0x21, 0x27, 0x1c),
                rgb(0xf5, 0xe8, 0xc8),
                rgb(0xf2, 0xa9, 0x22),
                rgb(0x4e, 0xc2, 0x6a),
                rgb(0xf5, 0xb5, 0x36),
                rgb(0xeb, 0x5a, 0x49),
            ),
            TtplayerClassicLight => (
                "TTPlayer Silver Blue Titlebar",
                rgb(0x16, 0x67, 0xb8),
                Color::WHITE,
                rgb(0x2e, 0xd4, 0x7a),
                rgb(0x38, 0xd4, 0x82),
                rgb(0xff, 0xc8, 0x4a),
                rgb(0xff, 0x6e, 0x5c),
            ),
            TtplayerClassicDark => (
                "TTPlayer Spectrum Titlebar",
                rgb(0x0f, 0x1c, 0x2e),
                rgb(0xe8, 0xf2, 0xfc),
                rgb(0x2e, 0xd4, 0x7a),
                rgb(0x38, 0xd4, 0x82),
                rgb(0xed, 0xb0, 0x40),
                rgb(0xed, 0x5c, 0x55),
            ),
        };
        Theme::custom(
            name,
            iced::theme::Palette { background: bg, text, primary, success, warning, danger },
        )
    }

    pub(crate) fn taskbar_spec(self) -> ClassicTaskbarSpec {
        use ClassicThemeChrome::*;
        match self {
            WindowsXpLight => ClassicTaskbarSpec {
                theme_name: "Windows XP Luna Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x4f, 0x9b, 0xff),
                    rgb(0x2c, 0x77, 0xee),
                    rgb(0x21, 0x58, 0xd6),
                    rgb(0x19, 0x46, 0xb8),
                    rgb(0x11, 0x34, 0x94),
                ],
                bar_border: rgb(0x19, 0x41, 0xa5),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x72, 0xc9, 0x5f),
                    rgb(0x45, 0xa8, 0x3c),
                    rgb(0x34, 0x92, 0x2c),
                    rgb(0x25, 0x77, 0x20),
                ],
                start_border: rgb(0x1f, 0x66, 0x1a),
                start_right_radius: 12.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x2e, 0xb1, 0xff),
                    rgb(0x15, 0x98, 0xee),
                    rgb(0x0f, 0x87, 0xdf),
                    rgb(0x0a, 0x73, 0xc9),
                ],
                tray_border: rgb(0x4c, 0xc0, 0xff),
                theme_bg: rgb(0x21, 0x58, 0xd6),
                theme_primary: rgb(0x00, 0x54, 0xe3),
                show_desktop_peek: None,
            },
            WindowsXpDark => ClassicTaskbarSpec {
                theme_name: "Windows XP Royale Noir Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x2a, 0x45, 0x75),
                    rgb(0x18, 0x2b, 0x4e),
                    rgb(0x10, 0x1e, 0x38),
                    rgb(0x0b, 0x15, 0x29),
                    rgb(0x07, 0x0f, 0x1e),
                ],
                bar_border: rgb(0x1c, 0x30, 0x54),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x3a, 0x7e, 0x42),
                    rgb(0x28, 0x5d, 0x2f),
                    rgb(0x1f, 0x4c, 0x25),
                    rgb(0x16, 0x38, 0x1b),
                ],
                start_border: rgb(0x14, 0x32, 0x18),
                start_right_radius: 12.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x22, 0x5c, 0x96),
                    rgb(0x17, 0x45, 0x75),
                    rgb(0x11, 0x38, 0x62),
                    rgb(0x0c, 0x2b, 0x4d),
                ],
                tray_border: rgb(0x2f, 0x6d, 0xaa),
                theme_bg: rgb(0x10, 0x1e, 0x38),
                theme_primary: rgb(0x2e, 0x74, 0xe6),
                show_desktop_peek: None,
            },
            WindowsXpClassicLight => {
                let face = rgb(0xd4, 0xd0, 0xc8);
                ClassicTaskbarSpec {
                    theme_name: "Windows XP Classic Grey Taskbar",
                    bar_text: Color::BLACK,
                    bar_stops: [face; 5],
                    bar_border: Color::WHITE,
                    start_text: Color::BLACK,
                    start_stops: [face; 4],
                    start_border: Color::WHITE,
                    start_right_radius: 0.0,
                    tray_text: Color::BLACK,
                    tray_stops: [face; 4],
                    tray_border: rgb(0x80, 0x80, 0x80),
                    theme_bg: face,
                    theme_primary: rgb(0x0a, 0x24, 0x6a),
                    show_desktop_peek: None,
                }
            }
            WindowsXpClassicDark => ClassicTaskbarSpec {
                theme_name: "Windows XP Classic Dark Taskbar",
                bar_text: rgb(0xec, 0xea, 0xe4),
                bar_stops: [
                    rgb(0x36, 0x3a, 0x42),
                    rgb(0x28, 0x2c, 0x33),
                    rgb(0x22, 0x25, 0x2b),
                    rgb(0x1c, 0x1f, 0x24),
                    rgb(0x16, 0x18, 0x1c),
                ],
                bar_border: rgb(0x4a, 0x50, 0x5c),
                start_text: rgb(0xec, 0xea, 0xe4),
                start_stops: [
                    rgb(0x42, 0x48, 0x54),
                    rgb(0x32, 0x37, 0x40),
                    rgb(0x29, 0x2d, 0x35),
                    rgb(0x20, 0x23, 0x2a),
                ],
                start_border: rgb(0x5c, 0x64, 0x73),
                start_right_radius: 2.0,
                tray_text: rgb(0xec, 0xea, 0xe4),
                tray_stops: [
                    rgb(0x17, 0x19, 0x1e),
                    rgb(0x1b, 0x1e, 0x23),
                    rgb(0x1e, 0x21, 0x27),
                    rgb(0x24, 0x28, 0x2f),
                ],
                tray_border: rgb(0x4a, 0x50, 0x5c),
                theme_bg: rgb(0x22, 0x25, 0x2b),
                theme_primary: rgb(0x4b, 0x83, 0xbd),
                show_desktop_peek: None,
            },
            Windows7GlassLight | Windows7GlassDark => {
                let palette = self.titlebar_theme().palette();
                let tint = palette.background;
                let shine = Color::WHITE.scale_alpha(0.42);
                let edge = rgb(0x0a, 0x37, 0x59).scale_alpha(0.48);
                ClassicTaskbarSpec {
                    theme_name: if self.is_dark() {
                        "Windows 7 Smoked Glass Superbar"
                    } else {
                        "Windows 7 Clear Glass Superbar"
                    },
                    bar_text: palette.text,
                    bar_stops: [
                        shine,
                        tint.scale_alpha(0.26),
                        tint.scale_alpha(0.12),
                        tint.scale_alpha(0.18),
                        tint.scale_alpha(0.30),
                    ],
                    bar_border: edge,
                    start_text: palette.text,
                    start_stops: [
                        rgb(0x9c, 0xe9, 0xff).scale_alpha(0.36),
                        rgb(0x1b, 0x83, 0xc0).scale_alpha(0.34),
                        rgb(0x0d, 0x45, 0x77).scale_alpha(0.46),
                        rgb(0x4a, 0xb6, 0xe4).scale_alpha(0.30),
                    ],
                    start_border: shine,
                    start_right_radius: 15.0,
                    tray_text: palette.text,
                    tray_stops: [
                        Color::WHITE.scale_alpha(0.13),
                        Color::TRANSPARENT,
                        tint.scale_alpha(0.10),
                        tint.scale_alpha(0.16),
                    ],
                    tray_border: edge,
                    theme_bg: tint,
                    theme_primary: palette.primary,
                    show_desktop_peek: Some((shine, tint.scale_alpha(0.16), edge)),
                }
            }
            Windows7Light => ClassicTaskbarSpec {
                theme_name: "Windows 7 Aero Superbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x7c, 0xc2, 0xf6),
                    rgb(0x48, 0x9a, 0xe2),
                    rgb(0x26, 0x78, 0xc8),
                    rgb(0x36, 0x8a, 0xd6),
                    rgb(0x4a, 0x9e, 0xe4),
                ],
                bar_border: rgb(0x2a, 0x6a, 0xac),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x88, 0xdc, 0xff),
                    rgb(0x2c, 0x9e, 0xf2),
                    rgb(0x12, 0x6d, 0xcc),
                    rgb(0x28, 0xad, 0xf4),
                ],
                start_border: rgb(0x9e, 0xe2, 0xff),
                start_right_radius: 15.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x76, 0xc0, 0xf6),
                    rgb(0x42, 0x96, 0xe0),
                    rgb(0x25, 0x78, 0xc8),
                    rgb(0x3a, 0x8e, 0xd8),
                ],
                tray_border: rgb(0x96, 0xd2, 0xfc),
                theme_bg: rgb(0x26, 0x78, 0xc8),
                theme_primary: rgb(0x00, 0x67, 0xc0),
                show_desktop_peek: Some((
                    rgb(0xb8, 0xe2, 0xff),
                    rgb(0x5a, 0xae, 0xee),
                    rgb(0xd8, 0xf2, 0xff),
                )),
            },
            Windows7Dark => ClassicTaskbarSpec {
                theme_name: "Windows 7 Dark Aero Superbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x2c, 0x4b, 0x76),
                    rgb(0x1a, 0x31, 0x52),
                    rgb(0x0f, 0x20, 0x38),
                    rgb(0x15, 0x2c, 0x4a),
                    rgb(0x1c, 0x38, 0x5c),
                ],
                bar_border: rgb(0x35, 0x5c, 0x8a),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x3f, 0x94, 0xd8),
                    rgb(0x1e, 0x62, 0xa6),
                    rgb(0x11, 0x41, 0x75),
                    rgb(0x1c, 0x70, 0xb2),
                ],
                start_border: rgb(0x52, 0xa4, 0xe4),
                start_right_radius: 15.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x2b, 0x4e, 0x7a),
                    rgb(0x1a, 0x35, 0x58),
                    rgb(0x10, 0x23, 0x3d),
                    rgb(0x17, 0x31, 0x54),
                ],
                tray_border: rgb(0x42, 0x72, 0xa8),
                theme_bg: rgb(0x0f, 0x20, 0x38),
                theme_primary: rgb(0x2c, 0x84, 0xe8),
                show_desktop_peek: Some((
                    rgb(0x3a, 0x62, 0x94),
                    rgb(0x19, 0x35, 0x5a),
                    rgb(0x64, 0x98, 0xd0),
                )),
            },
            Qq2009Light => ClassicTaskbarSpec {
                theme_name: "QQ 2009 Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x54, 0xc3, 0xff),
                    rgb(0x28, 0x9e, 0xf0),
                    rgb(0x18, 0x88, 0xe2),
                    rgb(0x12, 0x7a, 0xd4),
                    rgb(0x0c, 0x68, 0xbe),
                ],
                bar_border: rgb(0x10, 0x72, 0xc6),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x42, 0xdc, 0xff),
                    rgb(0x14, 0xb8, 0xf4),
                    rgb(0x06, 0x9a, 0xdf),
                    rgb(0x04, 0x82, 0xc8),
                ],
                start_border: rgb(0x52, 0xd8, 0xff),
                start_right_radius: 11.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x46, 0xbd, 0xff),
                    rgb(0x20, 0x9a, 0xee),
                    rgb(0x14, 0x88, 0xdf),
                    rgb(0x0e, 0x74, 0xcc),
                ],
                tray_border: rgb(0x6c, 0xd0, 0xff),
                theme_bg: rgb(0x18, 0x88, 0xe2),
                theme_primary: rgb(0x0f, 0x7c, 0xd6),
                show_desktop_peek: None,
            },
            Qq2009Dark => ClassicTaskbarSpec {
                theme_name: "QQ 2009 Dark Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x1c, 0x47, 0x76),
                    rgb(0x13, 0x33, 0x58),
                    rgb(0x0c, 0x24, 0x42),
                    rgb(0x09, 0x1c, 0x34),
                    rgb(0x06, 0x14, 0x26),
                ],
                bar_border: rgb(0x24, 0x58, 0x8c),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x20, 0x7b, 0xb3),
                    rgb(0x15, 0x5c, 0x8a),
                    rgb(0x0f, 0x48, 0x70),
                    rgb(0x0a, 0x38, 0x5a),
                ],
                start_border: rgb(0x2d, 0x88, 0xbf),
                start_right_radius: 11.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x1c, 0x54, 0x88),
                    rgb(0x13, 0x3d, 0x66),
                    rgb(0x0d, 0x2f, 0x52),
                    rgb(0x09, 0x24, 0x40),
                ],
                tray_border: rgb(0x2c, 0x6d, 0xa6),
                theme_bg: rgb(0x0c, 0x24, 0x42),
                theme_primary: rgb(0x26, 0x94, 0xeb),
                show_desktop_peek: None,
            },
            WechatLight => ClassicTaskbarSpec {
                theme_name: "WeChat Desktop Bar",
                bar_text: rgb(0x19, 0x19, 0x19),
                bar_stops: [
                    rgb(0xf2, 0xf2, 0xf2),
                    rgb(0xee, 0xee, 0xee),
                    rgb(0xec, 0xec, 0xec),
                    rgb(0xea, 0xea, 0xea),
                    rgb(0xe6, 0xe6, 0xe6),
                ],
                bar_border: rgb(0xdc, 0xdc, 0xdc),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x09, 0xc9, 0x65),
                    rgb(0x07, 0xc1, 0x60),
                    rgb(0x06, 0xb5, 0x59),
                    rgb(0x05, 0xa6, 0x51),
                ],
                start_border: rgb(0x06, 0xa8, 0x52),
                start_right_radius: 6.0,
                tray_text: rgb(0x19, 0x19, 0x19),
                tray_stops: [
                    rgb(0xea, 0xea, 0xea),
                    rgb(0xec, 0xec, 0xec),
                    rgb(0xee, 0xee, 0xee),
                    rgb(0xf0, 0xf0, 0xf0),
                ],
                tray_border: rgb(0xdc, 0xdc, 0xdc),
                theme_bg: rgb(0xec, 0xec, 0xec),
                theme_primary: rgb(0x07, 0xc1, 0x60),
                show_desktop_peek: None,
            },
            WechatDark => ClassicTaskbarSpec {
                theme_name: "WeChat Dark Bar",
                bar_text: rgb(0xe8, 0xe8, 0xe8),
                bar_stops: [
                    rgb(0x22, 0x22, 0x22),
                    rgb(0x1d, 0x1d, 0x1d),
                    rgb(0x19, 0x19, 0x19),
                    rgb(0x17, 0x17, 0x17),
                    rgb(0x14, 0x14, 0x14),
                ],
                bar_border: rgb(0x2b, 0x2b, 0x2b),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x09, 0xc9, 0x65),
                    rgb(0x07, 0xc1, 0x60),
                    rgb(0x06, 0xb0, 0x56),
                    rgb(0x05, 0x9e, 0x4d),
                ],
                start_border: rgb(0x07, 0xc1, 0x60),
                start_right_radius: 6.0,
                tray_text: rgb(0xe8, 0xe8, 0xe8),
                tray_stops: [
                    rgb(0x20, 0x20, 0x20),
                    rgb(0x1c, 0x1c, 0x1c),
                    rgb(0x19, 0x19, 0x19),
                    rgb(0x16, 0x16, 0x16),
                ],
                tray_border: rgb(0x2d, 0x2d, 0x2d),
                theme_bg: rgb(0x19, 0x19, 0x19),
                theme_primary: rgb(0x07, 0xc1, 0x60),
                show_desktop_peek: None,
            },
            CrossfireLight => ClassicTaskbarSpec {
                theme_name: "CrossFire Tactical Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x52, 0x45, 0x3b),
                    rgb(0x3b, 0x31, 0x29),
                    rgb(0x2c, 0x24, 0x1e),
                    rgb(0x22, 0x1c, 0x17),
                    rgb(0x1a, 0x15, 0x12),
                ],
                bar_border: rgb(0x8a, 0x46, 0x18),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xf2, 0x85, 0x2c),
                    rgb(0xd9, 0x62, 0x18),
                    rgb(0xbf, 0x4c, 0x10),
                    rgb(0x9e, 0x3b, 0x0b),
                ],
                start_border: rgb(0xff, 0x9e, 0x47),
                start_right_radius: 4.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x63, 0x4e, 0x3d),
                    rgb(0x4a, 0x39, 0x2c),
                    rgb(0x3b, 0x2d, 0x22),
                    rgb(0x2e, 0x23, 0x1a),
                ],
                tray_border: rgb(0x9e, 0x56, 0x22),
                theme_bg: rgb(0x2c, 0x24, 0x1e),
                theme_primary: rgb(0xc4, 0x4d, 0x14),
                show_desktop_peek: None,
            },
            CrossfireDark => ClassicTaskbarSpec {
                theme_name: "CrossFire Night Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x2e, 0x28, 0x23),
                    rgb(0x1f, 0x1c, 0x19),
                    rgb(0x16, 0x14, 0x13),
                    rgb(0x10, 0x0f, 0x0e),
                    rgb(0x0b, 0x0a, 0x0a),
                ],
                bar_border: rgb(0x73, 0x3e, 0x17),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xe0, 0x6c, 0x20),
                    rgb(0xb8, 0x4d, 0x12),
                    rgb(0x99, 0x3c, 0x0d),
                    rgb(0x7a, 0x2e, 0x09),
                ],
                start_border: rgb(0xf0, 0x85, 0x35),
                start_right_radius: 4.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x3b, 0x30, 0x27),
                    rgb(0x29, 0x22, 0x1c),
                    rgb(0x1f, 0x1a, 0x16),
                    rgb(0x17, 0x13, 0x10),
                ],
                tray_border: rgb(0x82, 0x4a, 0x1f),
                theme_bg: rgb(0x16, 0x14, 0x13),
                theme_primary: rgb(0xf0, 0x7c, 0x28),
                show_desktop_peek: None,
            },
            QqSpeedLight => ClassicTaskbarSpec {
                theme_name: "QQ Speed Nitro Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x38, 0xc2, 0xff),
                    rgb(0x18, 0x94, 0xf2),
                    rgb(0x06, 0x76, 0xe3),
                    rgb(0x02, 0x62, 0xc9),
                    rgb(0x00, 0x4e, 0xad),
                ],
                bar_border: rgb(0x1e, 0x88, 0xf0),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xff, 0x98, 0x38),
                    rgb(0xf2, 0x6d, 0x18),
                    rgb(0xd9, 0x54, 0x0d),
                    rgb(0xb8, 0x40, 0x08),
                ],
                start_border: rgb(0xff, 0xb8, 0x66),
                start_right_radius: 14.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x2e, 0xc8, 0xff),
                    rgb(0x10, 0x9e, 0xee),
                    rgb(0x08, 0x86, 0xdc),
                    rgb(0x04, 0x70, 0xc2),
                ],
                tray_border: rgb(0x66, 0xd9, 0xff),
                theme_bg: rgb(0x04, 0x6e, 0xd8),
                theme_primary: rgb(0x00, 0x66, 0xe0),
                show_desktop_peek: None,
            },
            QqSpeedDark => ClassicTaskbarSpec {
                theme_name: "QQ Speed Night Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x1b, 0x3c, 0x7a),
                    rgb(0x12, 0x28, 0x57),
                    rgb(0x0b, 0x1a, 0x3d),
                    rgb(0x08, 0x13, 0x2e),
                    rgb(0x05, 0x0d, 0x21),
                ],
                bar_border: rgb(0x24, 0x58, 0xa8),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x26, 0xb8, 0xff),
                    rgb(0x14, 0x88, 0xe6),
                    rgb(0x0e, 0x6b, 0xc7),
                    rgb(0x0a, 0x52, 0xa3),
                ],
                start_border: rgb(0x52, 0xcc, 0xff),
                start_right_radius: 14.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x24, 0x45, 0x8a),
                    rgb(0x18, 0x30, 0x66),
                    rgb(0x11, 0x23, 0x4f),
                    rgb(0x0c, 0x19, 0x3b),
                ],
                tray_border: rgb(0x36, 0x6d, 0xc2),
                theme_bg: rgb(0x0b, 0x1a, 0x3d),
                theme_primary: rgb(0x2e, 0xa4, 0xff),
                show_desktop_peek: None,
            },
            NeedForSpeedLight => ClassicTaskbarSpec {
                theme_name: "Need for Speed Pursuit Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x42, 0x55, 0x6e),
                    rgb(0x2e, 0x3d, 0x52),
                    rgb(0x22, 0x2e, 0x40),
                    rgb(0x1a, 0x24, 0x33),
                    rgb(0x13, 0x1b, 0x28),
                ],
                bar_border: rgb(0x38, 0x4c, 0x66),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xf2, 0x68, 0x26),
                    rgb(0xd9, 0x4b, 0x14),
                    rgb(0xbf, 0x3b, 0x0d),
                    rgb(0x9e, 0x2e, 0x08),
                ],
                start_border: rgb(0xff, 0x88, 0x4d),
                start_right_radius: 6.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x4a, 0x60, 0x7d),
                    rgb(0x34, 0x46, 0x5e),
                    rgb(0x28, 0x38, 0x4d),
                    rgb(0x1e, 0x2b, 0x3d),
                ],
                tray_border: rgb(0x5c, 0x78, 0x99),
                theme_bg: rgb(0x22, 0x2e, 0x40),
                theme_primary: rgb(0xc7, 0x43, 0x12),
                show_desktop_peek: None,
            },
            NeedForSpeedDark => ClassicTaskbarSpec {
                theme_name: "Need for Speed Underground Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x22, 0x2e, 0x42),
                    rgb(0x15, 0x1e, 0x2e),
                    rgb(0x0e, 0x14, 0x21),
                    rgb(0x0a, 0x0f, 0x19),
                    rgb(0x07, 0x0a, 0x12),
                ],
                bar_border: rgb(0x33, 0x47, 0x63),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xf5, 0x68, 0x28),
                    rgb(0xcc, 0x49, 0x14),
                    rgb(0xad, 0x3a, 0x0e),
                    rgb(0x8c, 0x2c, 0x09),
                ],
                start_border: rgb(0xff, 0x85, 0x47),
                start_right_radius: 6.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x18, 0x4c, 0x5e),
                    rgb(0x11, 0x38, 0x47),
                    rgb(0x0d, 0x2b, 0x38),
                    rgb(0x09, 0x20, 0x2b),
                ],
                tray_border: rgb(0x24, 0x7a, 0x94),
                theme_bg: rgb(0x0e, 0x14, 0x21),
                theme_primary: rgb(0xff, 0x6a, 0x2b),
                show_desktop_peek: None,
            },
            AvaWarfareLight => ClassicTaskbarSpec {
                theme_name: "A.V.A Tactical Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x52, 0x6b, 0x57),
                    rgb(0x3d, 0x52, 0x41),
                    rgb(0x30, 0x42, 0x34),
                    rgb(0x26, 0x36, 0x29),
                    rgb(0x1d, 0x2b, 0x20),
                ],
                bar_border: rgb(0x45, 0x5e, 0x4a),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x8c, 0x72, 0x38),
                    rgb(0x70, 0x59, 0x28),
                    rgb(0x5c, 0x48, 0x1e),
                    rgb(0x4a, 0x39, 0x16),
                ],
                start_border: rgb(0xb5, 0x95, 0x4d),
                start_right_radius: 4.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x48, 0x61, 0x4d),
                    rgb(0x36, 0x4a, 0x3a),
                    rgb(0x2b, 0x3d, 0x2f),
                    rgb(0x21, 0x30, 0x24),
                ],
                tray_border: rgb(0x63, 0x82, 0x69),
                theme_bg: rgb(0x30, 0x42, 0x34),
                theme_primary: rgb(0x36, 0x5c, 0x42),
                show_desktop_peek: None,
            },
            AvaWarfareDark => ClassicTaskbarSpec {
                theme_name: "A.V.A Night Recon Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x22, 0x36, 0x2b),
                    rgb(0x16, 0x24, 0x1d),
                    rgb(0x10, 0x1b, 0x15),
                    rgb(0x0b, 0x14, 0x10),
                    rgb(0x08, 0x0e, 0x0b),
                ],
                bar_border: rgb(0x2b, 0x4a, 0x38),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x3b, 0x99, 0x5b),
                    rgb(0x28, 0x75, 0x43),
                    rgb(0x1e, 0x5e, 0x35),
                    rgb(0x16, 0x47, 0x27),
                ],
                start_border: rgb(0x52, 0xbd, 0x76),
                start_right_radius: 4.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x21, 0x3b, 0x2d),
                    rgb(0x16, 0x29, 0x1f),
                    rgb(0x10, 0x20, 0x18),
                    rgb(0x0b, 0x17, 0x11),
                ],
                tray_border: rgb(0x36, 0x63, 0x49),
                theme_bg: rgb(0x10, 0x1b, 0x15),
                theme_primary: rgb(0x52, 0xb8, 0x74),
                show_desktop_peek: None,
            },
            HonorOfKingsLight => ClassicTaskbarSpec {
                theme_name: "Honor of Kings Canyon Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x26, 0x82, 0x94),
                    rgb(0x1b, 0x6a, 0x7d),
                    rgb(0x14, 0x55, 0x68),
                    rgb(0x0f, 0x45, 0x57),
                    rgb(0x0b, 0x36, 0x45),
                ],
                bar_border: rgb(0xb8, 0x8d, 0x35),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xd4, 0x9b, 0x35),
                    rgb(0xb5, 0x7d, 0x1e),
                    rgb(0x99, 0x66, 0x14),
                    rgb(0x7d, 0x51, 0x0d),
                ],
                start_border: rgb(0xf0, 0xc0, 0x5c),
                start_right_radius: 10.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x24, 0x7a, 0x8a),
                    rgb(0x19, 0x61, 0x70),
                    rgb(0x13, 0x4f, 0x5e),
                    rgb(0x0e, 0x3f, 0x4d),
                ],
                tray_border: rgb(0xc4, 0x9a, 0x42),
                theme_bg: rgb(0x14, 0x55, 0x68),
                theme_primary: rgb(0x96, 0x63, 0x12),
                show_desktop_peek: None,
            },
            HonorOfKingsDark => ClassicTaskbarSpec {
                theme_name: "Honor of Kings Overlord Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x26, 0x22, 0x4d),
                    rgb(0x19, 0x18, 0x38),
                    rgb(0x11, 0x12, 0x29),
                    rgb(0x0c, 0x0d, 0x20),
                    rgb(0x08, 0x09, 0x17),
                ],
                bar_border: rgb(0x8a, 0x69, 0x2b),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xc7, 0x8f, 0x2c),
                    rgb(0xa3, 0x70, 0x1c),
                    rgb(0x87, 0x5a, 0x13),
                    rgb(0x6e, 0x47, 0x0d),
                ],
                start_border: rgb(0xe6, 0xb2, 0x4e),
                start_right_radius: 10.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x36, 0x29, 0x63),
                    rgb(0x26, 0x1c, 0x4a),
                    rgb(0x1c, 0x15, 0x3b),
                    rgb(0x14, 0x0f, 0x2e),
                ],
                tray_border: rgb(0x6e, 0x56, 0xa8),
                theme_bg: rgb(0x11, 0x12, 0x29),
                theme_primary: rgb(0xe6, 0xb0, 0x4c),
                show_desktop_peek: None,
            },
            Dota1AncientsLight => ClassicTaskbarSpec {
                theme_name: "DotA Sentinel Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x45, 0x75, 0x42),
                    rgb(0x32, 0x5c, 0x30),
                    rgb(0x26, 0x4a, 0x25),
                    rgb(0x1e, 0x3c, 0x1d),
                    rgb(0x17, 0x2e, 0x16),
                ],
                bar_border: rgb(0x8a, 0x6d, 0x29),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xb8, 0x88, 0x28),
                    rgb(0x96, 0x6b, 0x1a),
                    rgb(0x7d, 0x57, 0x12),
                    rgb(0x66, 0x45, 0x0c),
                ],
                start_border: rgb(0xd9, 0xa8, 0x45),
                start_right_radius: 6.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x3e, 0x6b, 0x3b),
                    rgb(0x2d, 0x52, 0x2b),
                    rgb(0x23, 0x42, 0x22),
                    rgb(0x1b, 0x33, 0x1a),
                ],
                tray_border: rgb(0x9c, 0x7d, 0x33),
                theme_bg: rgb(0x26, 0x4a, 0x25),
                theme_primary: rgb(0x29, 0x6e, 0x32),
                show_desktop_peek: None,
            },
            Dota1AncientsDark => ClassicTaskbarSpec {
                theme_name: "DotA Frozen Throne Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x1f, 0x3a, 0x57),
                    rgb(0x14, 0x27, 0x3d),
                    rgb(0x0e, 0x1c, 0x2e),
                    rgb(0x0a, 0x14, 0x22),
                    rgb(0x07, 0x0e, 0x18),
                ],
                bar_border: rgb(0x2e, 0x5c, 0x87),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x2e, 0x94, 0xe0),
                    rgb(0x1c, 0x72, 0xb8),
                    rgb(0x14, 0x5b, 0x99),
                    rgb(0x0e, 0x46, 0x7a),
                ],
                start_border: rgb(0x5c, 0xb8, 0xff),
                start_right_radius: 6.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x22, 0x42, 0x63),
                    rgb(0x16, 0x2e, 0x47),
                    rgb(0x10, 0x23, 0x38),
                    rgb(0x0c, 0x1a, 0x2b),
                ],
                tray_border: rgb(0x3b, 0x70, 0xa3),
                theme_bg: rgb(0x0e, 0x1c, 0x2e),
                theme_primary: rgb(0x42, 0xa8, 0xf5),
                show_desktop_peek: None,
            },
            Dota2MapLight => ClassicTaskbarSpec {
                theme_name: "Dota 2 Radiant Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x49, 0x57, 0x51),
                    rgb(0x35, 0x40, 0x3c),
                    rgb(0x29, 0x33, 0x2f),
                    rgb(0x20, 0x28, 0x25),
                    rgb(0x18, 0x1e, 0x1c),
                ],
                bar_border: rgb(0x73, 0x32, 0x26),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xd4, 0x48, 0x2f),
                    rgb(0xb5, 0x35, 0x20),
                    rgb(0x99, 0x2a, 0x18),
                    rgb(0x7d, 0x20, 0x11),
                ],
                start_border: rgb(0xf0, 0x69, 0x50),
                start_right_radius: 6.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x3d, 0x52, 0x49),
                    rgb(0x2d, 0x3d, 0x36),
                    rgb(0x23, 0x30, 0x2b),
                    rgb(0x1b, 0x26, 0x22),
                ],
                tray_border: rgb(0x57, 0x75, 0x68),
                theme_bg: rgb(0x29, 0x33, 0x2f),
                theme_primary: rgb(0xa6, 0x35, 0x22),
                show_desktop_peek: None,
            },
            Dota2MapDark => ClassicTaskbarSpec {
                theme_name: "Dota 2 Dire Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x30, 0x22, 0x20),
                    rgb(0x20, 0x18, 0x18),
                    rgb(0x16, 0x12, 0x13),
                    rgb(0x10, 0x0e, 0x0f),
                    rgb(0x0b, 0x0a, 0x0b),
                ],
                bar_border: rgb(0x6e, 0x2d, 0x23),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xd9, 0x46, 0x2c),
                    rgb(0xb5, 0x33, 0x1d),
                    rgb(0x96, 0x27, 0x15),
                    rgb(0x78, 0x1d, 0x0e),
                ],
                start_border: rgb(0xf2, 0x66, 0x4d),
                start_right_radius: 6.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x3d, 0x26, 0x24),
                    rgb(0x2b, 0x1b, 0x1a),
                    rgb(0x21, 0x15, 0x15),
                    rgb(0x18, 0x10, 0x10),
                ],
                tray_border: rgb(0x7d, 0x37, 0x2c),
                theme_bg: rgb(0x16, 0x12, 0x13),
                theme_primary: rgb(0xeb, 0x53, 0x38),
                show_desktop_peek: None,
            },
            QqXuanwuLight => ClassicTaskbarSpec {
                theme_name: "QQ Dance Sakura Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0xf2, 0x63, 0xb1),
                    rgb(0xd6, 0x3e, 0x95),
                    rgb(0xba, 0x29, 0x7e),
                    rgb(0xa3, 0x20, 0x6d),
                    rgb(0x8c, 0x18, 0x5c),
                ],
                bar_border: rgb(0xc9, 0x34, 0x8a),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xb5, 0x66, 0xf5),
                    rgb(0x95, 0x42, 0xe0),
                    rgb(0x7c, 0x2d, 0xc7),
                    rgb(0x64, 0x20, 0xa8),
                ],
                start_border: rgb(0xd4, 0x99, 0xff),
                start_right_radius: 14.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0xed, 0x58, 0xa8),
                    rgb(0xcf, 0x36, 0x8c),
                    rgb(0xb5, 0x28, 0x78),
                    rgb(0x9c, 0x1e, 0x66),
                ],
                tray_border: rgb(0xff, 0x8c, 0xc9),
                theme_bg: rgb(0xba, 0x29, 0x7e),
                theme_primary: rgb(0xc2, 0x29, 0x78),
                show_desktop_peek: None,
            },
            AuditionLight => ClassicTaskbarSpec {
                theme_name: "Audition Rooftop Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x09, 0x8b, 0xa4),
                    rgb(0x00, 0x78, 0x92),
                    rgb(0x00, 0x66, 0x80),
                    rgb(0x00, 0x55, 0x73),
                    rgb(0x00, 0x44, 0x61),
                ],
                bar_border: rgb(0x00, 0xc6, 0xdb),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xd4, 0x54, 0x15),
                    rgb(0xbc, 0x42, 0x10),
                    rgb(0xa3, 0x37, 0x09),
                    rgb(0x87, 0x29, 0x07),
                ],
                start_border: rgb(0xff, 0xbc, 0x56),
                start_right_radius: 14.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x00, 0x89, 0xa2),
                    rgb(0x00, 0x75, 0x90),
                    rgb(0x00, 0x5f, 0x7a),
                    rgb(0x00, 0x49, 0x63),
                ],
                tray_border: rgb(0x69, 0xea, 0xff),
                theme_bg: rgb(0x00, 0x66, 0x80),
                theme_primary: rgb(0x00, 0x6a, 0x85),
                show_desktop_peek: None,
            },
            QqXuanwuDark => ClassicTaskbarSpec {
                theme_name: "QQ Dance Neon Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x45, 0x1f, 0x69),
                    rgb(0x2f, 0x15, 0x4a),
                    rgb(0x20, 0x0e, 0x34),
                    rgb(0x17, 0x0a, 0x26),
                    rgb(0x10, 0x07, 0x1c),
                ],
                bar_border: rgb(0x78, 0x38, 0x9c),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xe3, 0x49, 0x9e),
                    rgb(0xbd, 0x2d, 0x7e),
                    rgb(0x9e, 0x20, 0x67),
                    rgb(0x80, 0x17, 0x52),
                ],
                start_border: rgb(0xff, 0x75, 0xc2),
                start_right_radius: 14.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x52, 0x24, 0x7d),
                    rgb(0x3a, 0x19, 0x5c),
                    rgb(0x2b, 0x12, 0x47),
                    rgb(0x20, 0x0d, 0x36),
                ],
                tray_border: rgb(0x8c, 0x46, 0xb5),
                theme_bg: rgb(0x20, 0x0e, 0x34),
                theme_primary: rgb(0xf2, 0x64, 0xb6),
                show_desktop_peek: None,
            },
            AuditionDark => ClassicTaskbarSpec {
                theme_name: "Audition Midnight Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x25, 0x45, 0x82),
                    rgb(0x15, 0x2e, 0x60),
                    rgb(0x10, 0x1f, 0x45),
                    rgb(0x0a, 0x16, 0x34),
                    rgb(0x06, 0x0e, 0x25),
                ],
                bar_border: rgb(0x29, 0xd7, 0xf4),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xd4, 0x54, 0x15),
                    rgb(0xbc, 0x42, 0x10),
                    rgb(0xa3, 0x37, 0x09),
                    rgb(0x87, 0x29, 0x07),
                ],
                start_border: rgb(0xff, 0xbc, 0x56),
                start_right_radius: 14.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x22, 0x49, 0x81),
                    rgb(0x18, 0x34, 0x65),
                    rgb(0x12, 0x23, 0x4a),
                    rgb(0x09, 0x18, 0x37),
                ],
                tray_border: rgb(0x59, 0xdb, 0xff),
                theme_bg: rgb(0x10, 0x1f, 0x45),
                theme_primary: rgb(0x55, 0xea, 0xff),
                show_desktop_peek: None,
            },
            CounterStrikeLight => ClassicTaskbarSpec {
                theme_name: "Counter-Strike VGUI Taskbar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x60, 0x70, 0x4b),
                    rgb(0x4c, 0x59, 0x3a),
                    rgb(0x40, 0x4c, 0x30),
                    rgb(0x36, 0x40, 0x28),
                    rgb(0x2c, 0x34, 0x20),
                ],
                bar_border: rgb(0x2b, 0x33, 0x1f),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xc4, 0x82, 0x14),
                    rgb(0xa6, 0x6b, 0x0d),
                    rgb(0x8c, 0x58, 0x08),
                    rgb(0x73, 0x47, 0x05),
                ],
                start_border: rgb(0xe6, 0xa2, 0x2e),
                start_right_radius: 2.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x52, 0x61, 0x3f),
                    rgb(0x41, 0x4d, 0x32),
                    rgb(0x36, 0x40, 0x29),
                    rgb(0x2c, 0x34, 0x21),
                ],
                tray_border: rgb(0x6e, 0x7d, 0x56),
                theme_bg: rgb(0x40, 0x4c, 0x30),
                theme_primary: rgb(0x4a, 0x58, 0x38),
                show_desktop_peek: None,
            },
            CounterStrikeDark => ClassicTaskbarSpec {
                theme_name: "Counter-Strike Dark VGUI Taskbar",
                bar_text: rgb(0xf5, 0xe8, 0xc8),
                bar_stops: [
                    rgb(0x39, 0x42, 0x31),
                    rgb(0x29, 0x30, 0x23),
                    rgb(0x20, 0x26, 0x1b),
                    rgb(0x18, 0x1d, 0x14),
                    rgb(0x12, 0x16, 0x0f),
                ],
                bar_border: rgb(0x4c, 0x58, 0x44),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0xb8, 0x79, 0x12),
                    rgb(0x99, 0x62, 0x0c),
                    rgb(0x80, 0x50, 0x08),
                    rgb(0x66, 0x3f, 0x05),
                ],
                start_border: rgb(0xe0, 0x9b, 0x24),
                start_right_radius: 2.0,
                tray_text: rgb(0xf5, 0xe8, 0xc8),
                tray_stops: [
                    rgb(0x2d, 0x36, 0x26),
                    rgb(0x21, 0x27, 0x1c),
                    rgb(0x1a, 0x1f, 0x16),
                    rgb(0x14, 0x18, 0x11),
                ],
                tray_border: rgb(0x58, 0x66, 0x4e),
                theme_bg: rgb(0x20, 0x26, 0x1b),
                theme_primary: rgb(0xf2, 0xa9, 0x22),
                show_desktop_peek: None,
            },
            TtplayerClassicLight => ClassicTaskbarSpec {
                theme_name: "TTPlayer Silver Blue Bar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x45, 0x98, 0xe3),
                    rgb(0x24, 0x7a, 0xcc),
                    rgb(0x16, 0x66, 0xb5),
                    rgb(0x10, 0x56, 0x9e),
                    rgb(0x0b, 0x46, 0x85),
                ],
                bar_border: rgb(0x18, 0x6c, 0xbd),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x2e, 0xc4, 0x7e),
                    rgb(0x1b, 0xa3, 0x63),
                    rgb(0x12, 0x8a, 0x52),
                    rgb(0x0c, 0x70, 0x42),
                ],
                start_border: rgb(0x5c, 0xe0, 0xa2),
                start_right_radius: 8.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x38, 0x90, 0xde),
                    rgb(0x1e, 0x72, 0xc2),
                    rgb(0x14, 0x60, 0xad),
                    rgb(0x0e, 0x4f, 0x94),
                ],
                tray_border: rgb(0x5c, 0xb0, 0xf2),
                theme_bg: rgb(0x16, 0x66, 0xb5),
                theme_primary: rgb(0x0f, 0x68, 0xb8),
                show_desktop_peek: None,
            },
            TtplayerClassicDark => ClassicTaskbarSpec {
                theme_name: "TTPlayer Spectrum Bar",
                bar_text: Color::WHITE,
                bar_stops: [
                    rgb(0x1f, 0x38, 0x54),
                    rgb(0x14, 0x25, 0x3b),
                    rgb(0x0e, 0x1b, 0x2c),
                    rgb(0x0a, 0x14, 0x21),
                    rgb(0x07, 0x0e, 0x17),
                ],
                bar_border: rgb(0x24, 0x52, 0x73),
                start_text: Color::WHITE,
                start_stops: [
                    rgb(0x28, 0xb5, 0x6d),
                    rgb(0x1a, 0x8f, 0x53),
                    rgb(0x13, 0x75, 0x43),
                    rgb(0x0d, 0x5c, 0x34),
                ],
                start_border: rgb(0x4a, 0xd9, 0x8e),
                start_right_radius: 8.0,
                tray_text: Color::WHITE,
                tray_stops: [
                    rgb(0x1c, 0x42, 0x61),
                    rgb(0x13, 0x2f, 0x47),
                    rgb(0x0e, 0x24, 0x38),
                    rgb(0x0a, 0x1b, 0x2b),
                ],
                tray_border: rgb(0x2b, 0x68, 0x8f),
                theme_bg: rgb(0x0e, 0x1b, 0x2c),
                theme_primary: rgb(0x2e, 0xd4, 0x7a),
                show_desktop_peek: None,
            },
        }
    }
}

impl ClassicTaskbarSpec {
    pub(crate) fn start_style(self) -> container::Style {
        let [s0, s1, s2, s3] = self.start_stops;
        container::Style {
            text_color: Some(self.start_text),
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0))
                    .add_stop(0.0, s0)
                    .add_stop(0.45, s1)
                    .add_stop(0.52, s2)
                    .add_stop(1.0, s3),
            ))),
            border: Border {
                width: 1.0,
                color: self.start_border,
                radius: Radius {
                    top_left: 0.0,
                    top_right: self.start_right_radius,
                    bottom_right: self.start_right_radius,
                    bottom_left: 0.0,
                },
            },
            ..Default::default()
        }
    }

    pub(crate) fn tray_style(self) -> container::Style {
        let [s0, s1, s2, s3] = self.tray_stops;
        container::Style {
            text_color: Some(self.tray_text),
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0))
                    .add_stop(0.0, s0)
                    .add_stop(0.45, s1)
                    .add_stop(0.52, s2)
                    .add_stop(1.0, s3),
            ))),
            border: Border { width: 1.0, color: self.tray_border, radius: 0.0.into() },
            ..Default::default()
        }
    }

    pub(crate) fn bar_style(self) -> container::Style {
        let [s0, s1, s2, s3, s4] = self.bar_stops;
        container::Style {
            text_color: Some(self.bar_text),
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0))
                    .add_stop(0.0, s0)
                    .add_stop(0.45, s1)
                    .add_stop(0.50, s2)
                    .add_stop(0.88, s3)
                    .add_stop(1.0, s4),
            ))),
            border: Border { width: 1.0, color: self.bar_border, radius: 0.0.into() },
            ..Default::default()
        }
    }
}

#[cfg(test)]
#[path = "classic_chrome_tests.rs"]
mod classic_chrome_tests;
