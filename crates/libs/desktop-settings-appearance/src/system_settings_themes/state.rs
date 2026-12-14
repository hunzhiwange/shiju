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
    Assets,
    Chrome,
    Preview,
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
    pub cover_source: Option<String>,
    pub background_source: Option<String>,
    pub chat_header_source: Option<String>,
    pub chat_body_source: Option<String>,
    pub chat_input_source: Option<String>,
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
}

impl Default for ThemeEditorDraft {
    fn default() -> Self {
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
            cover_source: None,
            background_source: None,
            chat_header_source: None,
            chat_body_source: None,
            chat_input_source: None,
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemesSettingsState {
    pub entries:
        Vec<super::gallery::ThemeGalleryEntry>,
    pub page_index: usize,
    pub error: Option<String>,
    pub error_translation: Option<desktop_i18n::format::Message>,
    pub mode: ThemesSettingsMode,
    pub editor_tab: ThemeEditorTab,
    pub draft: Option<ThemeEditorDraft>,
    pub color_picker_target: Option<super::messages::ThemeColorPickerTarget>,
    pub color_picker_format: desktop_ui_controls::color_picker::ColorFormat,
}

impl Default for ThemesSettingsState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            page_index: 0,
            error: None,
            error_translation: None,
            mode: ThemesSettingsMode::List,
            editor_tab: ThemeEditorTab::Basics,
            draft: None,
            color_picker_target: None,
            color_picker_format: desktop_ui_controls::color_picker::ColorFormat::Hex,
        }
    }
}
