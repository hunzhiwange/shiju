use super::{
    BackdropPlatform, NativeWindowBackdrop, current_backdrop_platform,
    effective_backdrop_for_platform, normalize_backdrop_for_platform, supports_native_backdrop,
};

const ALL_BACKDROPS: [NativeWindowBackdrop; 8] = [
    NativeWindowBackdrop::None,
    NativeWindowBackdrop::SidebarVibrancy,
    NativeWindowBackdrop::UnderWindowVibrancy,
    NativeWindowBackdrop::HudVibrancy,
    NativeWindowBackdrop::LiquidGlass,
    NativeWindowBackdrop::Mica,
    NativeWindowBackdrop::MicaAlt,
    NativeWindowBackdrop::Acrylic,
];

#[test]
fn supports_native_backdrop_matches_target_contract() {
    assert_eq!(supports_native_backdrop(), cfg!(any(target_os = "macos", target_os = "windows")),);
}

#[test]
fn none_backdrop_passes_through_on_every_platform() {
    assert_eq!(
        effective_backdrop_for_platform(NativeWindowBackdrop::None),
        NativeWindowBackdrop::None,
    );
    for platform in
        [BackdropPlatform::MacOs, BackdropPlatform::Windows, BackdropPlatform::Unsupported]
    {
        assert_eq!(
            normalize_backdrop_for_platform(NativeWindowBackdrop::None, platform),
            NativeWindowBackdrop::None,
        );
    }
}

#[test]
fn macos_normalization_preserves_native_and_maps_windows_materials() {
    assert_eq!(
        normalize_backdrop_for_platform(
            NativeWindowBackdrop::SidebarVibrancy,
            BackdropPlatform::MacOs
        ),
        NativeWindowBackdrop::SidebarVibrancy,
    );
    assert_eq!(
        normalize_backdrop_for_platform(
            NativeWindowBackdrop::UnderWindowVibrancy,
            BackdropPlatform::MacOs
        ),
        NativeWindowBackdrop::UnderWindowVibrancy,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::HudVibrancy, BackdropPlatform::MacOs),
        NativeWindowBackdrop::HudVibrancy,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::LiquidGlass, BackdropPlatform::MacOs),
        NativeWindowBackdrop::LiquidGlass,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::Mica, BackdropPlatform::MacOs),
        NativeWindowBackdrop::UnderWindowVibrancy,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::MicaAlt, BackdropPlatform::MacOs),
        NativeWindowBackdrop::UnderWindowVibrancy,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::Acrylic, BackdropPlatform::MacOs),
        NativeWindowBackdrop::HudVibrancy,
    );
}

#[test]
fn windows_normalization_preserves_native_and_maps_macos_materials() {
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::Mica, BackdropPlatform::Windows),
        NativeWindowBackdrop::Mica,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::MicaAlt, BackdropPlatform::Windows),
        NativeWindowBackdrop::MicaAlt,
    );
    assert_eq!(
        normalize_backdrop_for_platform(NativeWindowBackdrop::Acrylic, BackdropPlatform::Windows),
        NativeWindowBackdrop::Acrylic,
    );
    assert_eq!(
        normalize_backdrop_for_platform(
            NativeWindowBackdrop::SidebarVibrancy,
            BackdropPlatform::Windows
        ),
        NativeWindowBackdrop::Mica,
    );
    assert_eq!(
        normalize_backdrop_for_platform(
            NativeWindowBackdrop::UnderWindowVibrancy,
            BackdropPlatform::Windows
        ),
        NativeWindowBackdrop::Mica,
    );
    assert_eq!(
        normalize_backdrop_for_platform(
            NativeWindowBackdrop::HudVibrancy,
            BackdropPlatform::Windows
        ),
        NativeWindowBackdrop::Acrylic,
    );
    assert_eq!(
        normalize_backdrop_for_platform(
            NativeWindowBackdrop::LiquidGlass,
            BackdropPlatform::Windows
        ),
        NativeWindowBackdrop::Acrylic,
    );
}

#[test]
fn unsupported_platforms_normalize_every_backdrop_to_none() {
    for backdrop in ALL_BACKDROPS {
        assert_eq!(
            normalize_backdrop_for_platform(backdrop, BackdropPlatform::Unsupported),
            NativeWindowBackdrop::None,
        );
    }
}

#[test]
fn effective_backdrop_delegates_to_current_platform() {
    let platform = current_backdrop_platform();
    for backdrop in ALL_BACKDROPS {
        assert_eq!(
            effective_backdrop_for_platform(backdrop),
            normalize_backdrop_for_platform(backdrop, platform),
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_glass_effect_probe_is_safe_and_deterministic() {
    let first = super::macos_glass_effect_class_available();
    let second = super::macos_glass_effect_class_available();
    assert_eq!(first, second);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_visual_effect_material_mapping_covers_all_variants() {
    use objc2_app_kit::NSVisualEffectMaterial;

    assert_eq!(super::macos_visual_effect_material(NativeWindowBackdrop::None), None);
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::SidebarVibrancy),
        Some(NSVisualEffectMaterial::Sidebar)
    );
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::UnderWindowVibrancy),
        Some(NSVisualEffectMaterial::UnderWindowBackground)
    );
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::HudVibrancy),
        Some(NSVisualEffectMaterial::HUDWindow)
    );
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::LiquidGlass),
        Some(NSVisualEffectMaterial::UnderWindowBackground)
    );
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::Mica),
        Some(NSVisualEffectMaterial::UnderWindowBackground)
    );
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::MicaAlt),
        Some(NSVisualEffectMaterial::UnderWindowBackground)
    );
    assert_eq!(
        super::macos_visual_effect_material(NativeWindowBackdrop::Acrylic),
        Some(NSVisualEffectMaterial::HUDWindow)
    );
}

#[cfg(target_os = "windows")]
#[test]
fn windows_dwm_backdrop_type_mapping_covers_all_variants() {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
    };

    assert_eq!(super::windows_dwm_backdrop_type(NativeWindowBackdrop::None), DWMSBT_NONE);
    assert_eq!(super::windows_dwm_backdrop_type(NativeWindowBackdrop::Mica), DWMSBT_MAINWINDOW);
    assert_eq!(
        super::windows_dwm_backdrop_type(NativeWindowBackdrop::MicaAlt),
        DWMSBT_TABBEDWINDOW
    );
    assert_eq!(
        super::windows_dwm_backdrop_type(NativeWindowBackdrop::Acrylic),
        DWMSBT_TRANSIENTWINDOW
    );
    assert_eq!(
        super::windows_dwm_backdrop_type(NativeWindowBackdrop::SidebarVibrancy),
        DWMSBT_MAINWINDOW
    );
    assert_eq!(
        super::windows_dwm_backdrop_type(NativeWindowBackdrop::UnderWindowVibrancy),
        DWMSBT_MAINWINDOW
    );
    assert_eq!(
        super::windows_dwm_backdrop_type(NativeWindowBackdrop::HudVibrancy),
        DWMSBT_TRANSIENTWINDOW
    );
    assert_eq!(
        super::windows_dwm_backdrop_type(NativeWindowBackdrop::LiquidGlass),
        DWMSBT_TRANSIENTWINDOW
    );
}
