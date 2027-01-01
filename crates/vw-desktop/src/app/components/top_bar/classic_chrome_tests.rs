use super::{ClassicThemeChrome, is_panoramic_theme_id};

const ALL_PANORAMIC_PAIRS: &[(&str, ClassicThemeChrome, &str, ClassicThemeChrome)] = &[
    (
        desktop_theme::WINDOWS_XP_BLISS_THEME_ID,
        ClassicThemeChrome::WindowsXpLight,
        desktop_theme::WINDOWS_XP_BLISS_DARK_THEME_ID,
        ClassicThemeChrome::WindowsXpDark,
    ),
    (
        desktop_theme::WINDOWS_XP_CLASSIC_THEME_ID,
        ClassicThemeChrome::WindowsXpClassicLight,
        desktop_theme::WINDOWS_XP_CLASSIC_DARK_THEME_ID,
        ClassicThemeChrome::WindowsXpClassicDark,
    ),
    (
        desktop_theme::WINDOWS_7_AERO_THEME_ID,
        ClassicThemeChrome::Windows7Light,
        desktop_theme::WINDOWS_7_AERO_DARK_THEME_ID,
        ClassicThemeChrome::Windows7Dark,
    ),
    (
        desktop_theme::WINDOWS_7_GLASS_THEME_ID,
        ClassicThemeChrome::Windows7GlassLight,
        desktop_theme::WINDOWS_7_GLASS_DARK_THEME_ID,
        ClassicThemeChrome::Windows7GlassDark,
    ),
    (
        desktop_theme::QQ_2009_THEME_ID,
        ClassicThemeChrome::Qq2009Light,
        desktop_theme::QQ_2009_DARK_THEME_ID,
        ClassicThemeChrome::Qq2009Dark,
    ),
    (
        desktop_theme::WECHAT_THEME_ID,
        ClassicThemeChrome::WechatLight,
        desktop_theme::WECHAT_DARK_THEME_ID,
        ClassicThemeChrome::WechatDark,
    ),
    (
        desktop_theme::CROSSFIRE_THEME_ID,
        ClassicThemeChrome::CrossfireLight,
        desktop_theme::CROSSFIRE_DARK_THEME_ID,
        ClassicThemeChrome::CrossfireDark,
    ),
    (
        desktop_theme::QQ_SPEED_THEME_ID,
        ClassicThemeChrome::QqSpeedLight,
        desktop_theme::QQ_SPEED_DARK_THEME_ID,
        ClassicThemeChrome::QqSpeedDark,
    ),
    (
        desktop_theme::NEED_FOR_SPEED_THEME_ID,
        ClassicThemeChrome::NeedForSpeedLight,
        desktop_theme::NEED_FOR_SPEED_DARK_THEME_ID,
        ClassicThemeChrome::NeedForSpeedDark,
    ),
    (
        desktop_theme::AVA_WARFARE_THEME_ID,
        ClassicThemeChrome::AvaWarfareLight,
        desktop_theme::AVA_WARFARE_DARK_THEME_ID,
        ClassicThemeChrome::AvaWarfareDark,
    ),
    (
        desktop_theme::HONOR_OF_KINGS_THEME_ID,
        ClassicThemeChrome::HonorOfKingsLight,
        desktop_theme::HONOR_OF_KINGS_DARK_THEME_ID,
        ClassicThemeChrome::HonorOfKingsDark,
    ),
    (
        desktop_theme::DOTA1_ANCIENTS_THEME_ID,
        ClassicThemeChrome::Dota1AncientsLight,
        desktop_theme::DOTA1_ANCIENTS_DARK_THEME_ID,
        ClassicThemeChrome::Dota1AncientsDark,
    ),
    (
        desktop_theme::DOTA2_MAP_THEME_ID,
        ClassicThemeChrome::Dota2MapLight,
        desktop_theme::DOTA2_MAP_DARK_THEME_ID,
        ClassicThemeChrome::Dota2MapDark,
    ),
    (
        desktop_theme::QQ_XUANWU_THEME_ID,
        ClassicThemeChrome::QqXuanwuLight,
        desktop_theme::QQ_XUANWU_DARK_THEME_ID,
        ClassicThemeChrome::QqXuanwuDark,
    ),
    (
        desktop_theme::AUDITION_THEME_ID,
        ClassicThemeChrome::AuditionLight,
        desktop_theme::AUDITION_DARK_THEME_ID,
        ClassicThemeChrome::AuditionDark,
    ),
    (
        desktop_theme::COUNTER_STRIKE_THEME_ID,
        ClassicThemeChrome::CounterStrikeLight,
        desktop_theme::COUNTER_STRIKE_DARK_THEME_ID,
        ClassicThemeChrome::CounterStrikeDark,
    ),
    (
        desktop_theme::TTPLAYER_CLASSIC_THEME_ID,
        ClassicThemeChrome::TtplayerClassicLight,
        desktop_theme::TTPLAYER_CLASSIC_DARK_THEME_ID,
        ClassicThemeChrome::TtplayerClassicDark,
    ),
];

#[test]
fn all_classic_panoramic_skins_expose_readable_titlebars_and_taskbars() {
    assert!(!is_panoramic_theme_id(desktop_theme::SHIJU_THEME_ID));
    assert!(!is_panoramic_theme_id(desktop_theme::OBSIDIAN_GLASS_THEME_ID));

    for &(light_id, light_chrome, dark_id, dark_chrome) in ALL_PANORAMIC_PAIRS {
        assert!(is_panoramic_theme_id(light_id), "{light_id} must be panoramic");
        assert!(is_panoramic_theme_id(dark_id), "{dark_id} must be panoramic");
        assert!(!light_chrome.is_dark(), "{light_chrome:?} must be light");
        assert!(dark_chrome.is_dark(), "{dark_chrome:?} must be dark");

        for chrome in [light_chrome, dark_chrome] {
            let min_contrast = if chrome == ClassicThemeChrome::Qq2009Light { 3.0 } else { 4.5 };
            let title_style = chrome.titlebar_style();
            assert!(title_style.background.is_some());
            assert!(title_style.text_color.is_some());

            let title_theme = chrome.titlebar_theme();
            let tp = title_theme.palette();
            assert!(
                tp.text.relative_contrast(tp.background) >= min_contrast,
                "{chrome:?} titlebar text contrast {:.2} < {min_contrast}",
                tp.text.relative_contrast(tp.background)
            );

            let spec = chrome.taskbar_spec();
            assert!(!spec.theme_name.is_empty());
            assert!(
                spec.bar_text.relative_contrast(spec.theme_bg) >= min_contrast,
                "{chrome:?} taskbar text contrast {:.2} < {min_contrast}",
                spec.bar_text.relative_contrast(spec.theme_bg)
            );
            assert!(spec.start_style().background.is_some());
            assert!(spec.tray_style().background.is_some());
            assert!(spec.bar_style().background.is_some());
        }
    }
}
