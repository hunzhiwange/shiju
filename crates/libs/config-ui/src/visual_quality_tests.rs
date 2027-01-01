use super::{AppSystemSettingsConfig, AppUiConfig, VisualQualityMode, WindowBackdropMode};

#[test]
fn visual_quality_and_backdrop_defaults_from_empty_json() {
    let defaults = AppSystemSettingsConfig::default();
    assert_eq!(VisualQualityMode::default(), VisualQualityMode::Balanced);
    assert_eq!(WindowBackdropMode::default(), WindowBackdropMode::FollowTheme);
    assert_eq!(defaults.visual_quality_mode, VisualQualityMode::Balanced);
    assert_eq!(defaults.window_backdrop_mode, WindowBackdropMode::FollowTheme);
    assert!(defaults.ambient_glow_enabled);

    let from_empty: AppSystemSettingsConfig =
        serde_json::from_str("{}").expect("empty JSON should deserialize with visual defaults");
    assert_eq!(from_empty.visual_quality_mode, VisualQualityMode::Balanced);
    assert_eq!(from_empty.window_backdrop_mode, WindowBackdropMode::FollowTheme);
    assert!(from_empty.ambient_glow_enabled);

    let ui_from_empty: AppUiConfig =
        serde_json::from_str("{}").expect("empty AppUiConfig JSON should deserialize");
    assert_eq!(ui_from_empty.system_settings.visual_quality_mode, VisualQualityMode::Balanced);
    assert_eq!(ui_from_empty.system_settings.window_backdrop_mode, WindowBackdropMode::FollowTheme);
    assert!(ui_from_empty.system_settings.ambient_glow_enabled);
}

#[test]
fn visual_quality_mode_round_trips_snake_case() {
    for (mode, wire) in [
        (VisualQualityMode::Ultra, "ultra"),
        (VisualQualityMode::Balanced, "balanced"),
        (VisualQualityMode::ReducedTransparency, "reduced_transparency"),
    ] {
        assert_eq!(serde_json::to_value(mode).unwrap(), serde_json::json!(wire));
        assert_eq!(
            serde_json::from_value::<VisualQualityMode>(serde_json::json!(wire)).unwrap(),
            mode
        );

        let settings = AppSystemSettingsConfig { visual_quality_mode: mode, ..Default::default() };
        let encoded = serde_json::to_value(&settings).unwrap();
        assert_eq!(encoded["visual_quality_mode"], wire);
        let decoded: AppSystemSettingsConfig = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.visual_quality_mode, mode);
    }

    for invalid in [serde_json::json!("Ultra"), serde_json::json!("fast"), serde_json::json!("")] {
        assert!(serde_json::from_value::<VisualQualityMode>(invalid).is_err());
    }
}

#[test]
fn window_backdrop_mode_round_trips_snake_case() {
    for (mode, wire) in [
        (WindowBackdropMode::FollowTheme, "follow_theme"),
        (WindowBackdropMode::Off, "off"),
        (WindowBackdropMode::NativeVibrancy, "native_vibrancy"),
    ] {
        assert_eq!(serde_json::to_value(mode).unwrap(), serde_json::json!(wire));
        assert_eq!(
            serde_json::from_value::<WindowBackdropMode>(serde_json::json!(wire)).unwrap(),
            mode
        );

        let settings = AppSystemSettingsConfig { window_backdrop_mode: mode, ..Default::default() };
        let encoded = serde_json::to_value(&settings).unwrap();
        assert_eq!(encoded["window_backdrop_mode"], wire);
        let decoded: AppSystemSettingsConfig = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.window_backdrop_mode, mode);
    }

    for invalid in
        [serde_json::json!("FollowTheme"), serde_json::json!("mica"), serde_json::json!("")]
    {
        assert!(serde_json::from_value::<WindowBackdropMode>(invalid).is_err());
    }
}

#[test]
fn ambient_glow_enabled_preserves_explicit_false() {
    let settings: AppSystemSettingsConfig =
        serde_json::from_value(serde_json::json!({"ambient_glow_enabled": false})).unwrap();
    assert!(!settings.ambient_glow_enabled);

    let encoded = serde_json::to_value(&settings).unwrap();
    assert_eq!(encoded["ambient_glow_enabled"], false);
    let decoded: AppSystemSettingsConfig = serde_json::from_value(encoded).unwrap();
    assert!(!decoded.ambient_glow_enabled);
}

#[test]
fn visual_quality_settings_generate_valid_json_schema() {
    let settings_schema =
        serde_json::to_value(schemars::schema_for!(AppSystemSettingsConfig)).unwrap();
    assert!(settings_schema["properties"].get("visual_quality_mode").is_some());
    assert!(settings_schema["properties"].get("window_backdrop_mode").is_some());
    assert!(settings_schema["properties"].get("ambient_glow_enabled").is_some());

    let quality_schema = serde_json::to_value(schemars::schema_for!(VisualQualityMode)).unwrap();
    let quality_json = serde_json::to_string(&quality_schema).unwrap();
    for expected in ["ultra", "balanced", "reduced_transparency"] {
        assert!(quality_json.contains(expected), "missing {expected} in {quality_json}");
    }

    let backdrop_schema = serde_json::to_value(schemars::schema_for!(WindowBackdropMode)).unwrap();
    let backdrop_json = serde_json::to_string(&backdrop_schema).unwrap();
    for expected in ["follow_theme", "off", "native_vibrancy"] {
        assert!(backdrop_json.contains(expected), "missing {expected} in {backdrop_json}");
    }
}
