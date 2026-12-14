use iced::widget::Id;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
pub struct State {
    pub blank_editor: iced::widget::text_editor::Content,
    pub editor_metrics_preview: crate::metrics::MetricsPreview,
    pub editor_config_persistence: crate::persistence::ConfigPersistence,
    pub preview_scroll_id: Id,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_overlay: iced_code_editor::LspOverlayState,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_disabled: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub copied_lsp_command: Option<desktop_lsp::install::Server>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_copy_generation: u64,
    #[cfg(not(target_arch = "wasm32"))]
    pub installing_lsp: Option<desktop_lsp::install::Server>,
    #[cfg(not(target_arch = "wasm32"))]
    pub installed_lsp: Vec<desktop_lsp::install::Server>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_applying_completion: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_hover_anchor: Option<(String, iced_code_editor::LspPosition)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_overlay_path: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_hover_pending: Option<super::LspHoverPending>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_hover_hide_deadline: Option<std::time::Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_progress: HashMap<String, HashMap<String, super::LspProgress>>,
    pub preview_messages: std::collections::HashMap<String, desktop_i18n::format::Message>,
    pub standalone_preview_messages: std::collections::HashMap<String, desktop_i18n::format::Message>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_status: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub lsp_status_message: Option<(String, desktop_i18n::format::Message)>,
    pub pending_preview_goto: Option<(String, usize, usize)>,
    pub preview_trace_back: Vec<(String, usize, usize)>,
    pub preview_trace_forward: Vec<(String, usize, usize)>,
    pub preview_trace_navigating: bool,
    pub previous_preview_path: Option<String>,
    pub show_preview_context_menu: bool,
    pub preview_context_target: Option<(String, usize, usize, usize, usize)>,
    pub preview_context_menu_pos: Option<(f32, f32)>,
    pub preview_nav_popup: Option<(String, f32, f32, Vec<(String, bool)>)>,
    pub show_preview_settings: bool,
    pub editor_popover: Option<crate::components::preview_panel::view::options::EditorPopover>,
    pub show_preview_fullscreen_overlay: bool,
    pub current_font_size: f32,
    pub current_line_height: f32,
    pub auto_adjust_line_height: bool,
    pub preview_auto_save_mode: config_ui::PreviewAutoSaveMode,
    pub save_state: super::tab::SaveState,
    pub current_language: iced_code_editor::i18n::Language,
}
impl State {
    pub fn new(system: &config_ui::AppSystemSettingsConfig) -> Self {
        Self {
            blank_editor: iced::widget::text_editor::Content::new(),
            editor_metrics_preview: Default::default(),
            editor_config_persistence: Default::default(),
            preview_scroll_id: iced::widget::Id::new("preview"),
            #[cfg(not(target_arch = "wasm32"))]
            lsp_overlay: iced_code_editor::LspOverlayState::new(),
            #[cfg(not(target_arch = "wasm32"))]
            lsp_disabled: !system.lsp_enabled,
            #[cfg(not(target_arch = "wasm32"))]
            copied_lsp_command: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_copy_generation: 0,
            #[cfg(not(target_arch = "wasm32"))]
            installing_lsp: None,
                #[cfg(not(target_arch = "wasm32"))]
            installed_lsp: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            lsp_applying_completion: false,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_hover_anchor: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_overlay_path: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_hover_pending: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_hover_hide_deadline: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_progress: HashMap::new(),
            preview_messages: std::collections::HashMap::new(),
            standalone_preview_messages: std::collections::HashMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            lsp_status: None,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_status_message: None,
            pending_preview_goto: None,
            preview_trace_back: Vec::new(),
            preview_trace_forward: Vec::new(),
            preview_trace_navigating: false,
            previous_preview_path: None,
            show_preview_context_menu: false,
            preview_context_target: None,
            preview_context_menu_pos: None,
            preview_nav_popup: None,
            show_preview_settings: false,
            editor_popover: None,
            show_preview_fullscreen_overlay: false,
            current_font_size: system.editor_font_size.max(1.0),
            current_line_height: system.editor_line_height.max(1.0),
            auto_adjust_line_height: system.editor_auto_line_height,
            preview_auto_save_mode: system.preview_auto_save,
            save_state: Default::default(),
            current_language: desktop_i18n::editor::language(system.desktop_locale),
        }
    }
}
