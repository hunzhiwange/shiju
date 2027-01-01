use crate::general_update::*;
use desktop_ui_controls::settings_navigation::GeneralSettingsTab;
#[test]
fn tab_selection_updates_general_settings_content() {
    let mut tab = GeneralSettingsTab::Interface;
    assert!(!select_tab(&mut tab, &mut None, GeneralSettingsTab::Editor));
    assert_eq!(tab, GeneralSettingsTab::Editor);
}
#[test]
fn theme_tab_selection_clears_error_and_refreshes_gallery() {
    let mut tab = GeneralSettingsTab::Interface;
    let mut error = Some("stale".to_owned());
    assert!(select_tab(&mut tab, &mut error, GeneralSettingsTab::Themes));
    assert_eq!(tab, GeneralSettingsTab::Themes);
    assert_eq!(error, None);
}
#[test]
fn timezone_selection_rejects_unknown_value() {
    let mut zone = "UTC".to_owned();
    assert!(!select_timezone(&mut zone, "Mars/Olympus_Mons"));
    assert_eq!(zone, "UTC");
    assert!(select_timezone(&mut zone, "Asia/Shanghai"));
    assert_eq!(zone, "Asia/Shanghai");
}

#[test]
fn visual_material_controls_update_state_and_register_fields() {
    use crate::general_fields;
    use config_ui::{VisualQualityMode, WindowBackdropMode};

    let mut quality = VisualQualityMode::Balanced;
    assert!(!select_visual_quality_mode(&mut quality, VisualQualityMode::Balanced));
    assert!(select_visual_quality_mode(&mut quality, VisualQualityMode::ReducedTransparency));
    assert_eq!(quality, VisualQualityMode::ReducedTransparency);

    let mut backdrop = WindowBackdropMode::FollowTheme;
    assert!(!select_window_backdrop_mode(&mut backdrop, WindowBackdropMode::FollowTheme));
    assert!(select_window_backdrop_mode(&mut backdrop, WindowBackdropMode::Off));
    assert_eq!(backdrop, WindowBackdropMode::Off);

    let mut glow = true;
    assert!(!toggle_ambient_glow(&mut glow, true));
    assert!(toggle_ambient_glow(&mut glow, false));
    assert!(!glow);

    assert!(general_fields::ALL.contains(&&general_fields::VISUAL_QUALITY_MODE));
    assert!(general_fields::ALL.contains(&&general_fields::WINDOW_BACKDROP_MODE));
    assert!(general_fields::ALL.contains(&&general_fields::AMBIENT_GLOW));
}
