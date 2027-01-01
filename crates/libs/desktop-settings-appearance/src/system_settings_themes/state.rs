use std::collections::BTreeMap;
use std::path::PathBuf;

use desktop_theme::{
    AmbientGlowStyle, ChromeDensity, GlassStyle, IconStrokeStyle, IconTintMode, ThemeIconSource,
    WindowBackdropPreference,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemesSettingsMode {
    #[default]
    List,
    Edit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeEditorTab {
    #[default]
    Basics,
    Palette,
    Glass,
    Assets,
    Icons,
    Chrome,
    Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeGlassPreset {
    ObsidianGlass,
    LiquidGlass,
    ClassicFrosted,
    SolidMinimal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ThemeGalleryBadge {
    pub glass_style: GlassStyle,
    pub has_custom_icons: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeEditorDraft {
    pub id: String,
    pub id_readonly: bool,
    pub builtin_base: Option<String>,
    pub name: String,
    pub tagline: String,
    pub background: String,
    pub text: String,
    pub primary: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub cover_relative: Option<String>,
    pub background_relative: Option<String>,
    pub chat_header_relative: Option<String>,
    pub chat_body_relative: Option<String>,
    pub chat_input_relative: Option<String>,
    pub sidebar_bg_relative: Option<String>,
    pub composer_rim_texture_relative: Option<String>,
    pub cover_source: Option<String>,
    pub background_source: Option<String>,
    pub chat_header_source: Option<String>,
    pub chat_body_source: Option<String>,
    pub chat_input_source: Option<String>,
    pub sidebar_bg_source: Option<String>,
    pub composer_rim_texture_source: Option<String>,
    pub chrome_input_bg: String,
    pub chrome_input_border: String,
    pub chrome_input_text: String,
    pub chrome_panel_bg: String,
    pub chrome_panel_border: String,
    pub chrome_button_bg: String,
    pub chrome_button_text: String,
    pub chrome_radius_px: String,
    pub chrome_panel_alpha: String,
    pub chrome_chat_header_alpha: String,
    pub chrome_chat_body_alpha: String,
    pub chrome_chat_input_alpha: String,
    pub chrome_chat_header_image_fit: String,
    pub chrome_chat_body_image_fit: String,
    pub chrome_chat_input_image_fit: String,
    pub glass_style: Option<GlassStyle>,
    pub blur_radius_px: Option<u8>,
    pub specular_intensity: Option<u8>,
    pub hairline_alpha: Option<u8>,
    pub ambient_glow: Option<AmbientGlowStyle>,
    pub window_backdrop: Option<WindowBackdropPreference>,
    pub sidebar_alpha: Option<u8>,
    pub topbar_alpha: Option<u8>,
    pub modal_alpha: Option<u8>,
    pub sidebar_fade_px: Option<u16>,
    pub chrome_density: Option<ChromeDensity>,
    pub icon_family: Option<String>,
    pub icon_stroke_style: Option<IconStrokeStyle>,
    pub icon_tint_mode: Option<IconTintMode>,
    pub icon_overrides: BTreeMap<String, ThemeIconSource>,
    pub icon_override_sources: BTreeMap<String, PathBuf>,
    pub selected_icon_slot: Option<String>,
    pub icon_search_query: String,
    pub icon_picker_family: String,
    pub icon_picker_page: usize,
    pub icon_picker_error: Option<String>,
}

impl Default for ThemeEditorDraft {
    fn default() -> Self {
        let default_slot = desktop_assets::assets::all_customizable_icon_slots()
            .first()
            .map(|slot| slot.slot_key.to_string());
        Self {
            id: "theme".to_string(),
            id_readonly: false,
            builtin_base: None,
            name: String::new(),
            tagline: String::new(),
            background: "#0f172a".to_string(),
            text: "#e2e8f0".to_string(),
            primary: "#38bdf8".to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
            cover_relative: None,
            background_relative: None,
            chat_header_relative: None,
            chat_body_relative: None,
            chat_input_relative: None,
            sidebar_bg_relative: None,
            composer_rim_texture_relative: None,
            cover_source: None,
            background_source: None,
            chat_header_source: None,
            chat_body_source: None,
            chat_input_source: None,
            sidebar_bg_source: None,
            composer_rim_texture_source: None,
            chrome_input_bg: String::new(),
            chrome_input_border: String::new(),
            chrome_input_text: String::new(),
            chrome_panel_bg: String::new(),
            chrome_panel_border: String::new(),
            chrome_button_bg: String::new(),
            chrome_button_text: String::new(),
            chrome_radius_px: String::new(),
            chrome_panel_alpha: String::new(),
            chrome_chat_header_alpha: String::new(),
            chrome_chat_body_alpha: String::new(),
            chrome_chat_input_alpha: String::new(),
            chrome_chat_header_image_fit: String::new(),
            chrome_chat_body_image_fit: String::new(),
            chrome_chat_input_image_fit: String::new(),
            glass_style: None,
            blur_radius_px: None,
            specular_intensity: None,
            hairline_alpha: None,
            ambient_glow: None,
            window_backdrop: None,
            sidebar_alpha: None,
            topbar_alpha: None,
            modal_alpha: None,
            sidebar_fade_px: None,
            chrome_density: None,
            icon_family: None,
            icon_stroke_style: None,
            icon_tint_mode: None,
            icon_overrides: BTreeMap::new(),
            icon_override_sources: BTreeMap::new(),
            selected_icon_slot: default_slot,
            icon_search_query: String::new(),
            icon_picker_family: "feather".to_string(),
            icon_picker_page: 0,
            icon_picker_error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemesSettingsState {
    pub entries: Vec<super::gallery::ThemeGalleryEntry>,
    pub entry_badges: BTreeMap<String, ThemeGalleryBadge>,
    pub page_index: usize,
    pub error: Option<String>,
    pub error_translation: Option<desktop_i18n::format::Message>,
    pub mode: ThemesSettingsMode,
    pub editor_tab: ThemeEditorTab,
    pub draft: Option<ThemeEditorDraft>,
    pub color_picker_target: Option<super::messages::ThemeColorPickerTarget>,
    pub color_picker_format: desktop_ui_controls::color_picker::ColorFormat,
    pub frosted_cache_revision: u64,
}

impl Default for ThemesSettingsState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            entry_badges: BTreeMap::new(),
            page_index: 0,
            error: None,
            error_translation: None,
            mode: ThemesSettingsMode::List,
            editor_tab: ThemeEditorTab::Basics,
            draft: None,
            color_picker_target: None,
            color_picker_format: desktop_ui_controls::color_picker::ColorFormat::Hex,
            frosted_cache_revision: 0,
        }
    }
}
