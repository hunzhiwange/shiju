// Shared by all windows of the desktop client. This controls visibility only.
static SHIJU_CLOUD_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn shiju_cloud_enabled() -> bool {
    SHIJU_CLOUD_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_shiju_cloud_enabled(enabled: bool) {
    SHIJU_CLOUD_ENABLED.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub use desktop_theme::chat_skin;
pub mod animated_switch;
pub mod animated_text;
pub mod code_copy;
pub mod color_picker;
pub mod employee_desk;
pub mod glass;
pub mod mermaid;
pub mod number_input;
pub mod overlays;
pub mod status_animation;
pub mod system_settings_common;

pub mod composer_icons;
pub mod single_line_label;
#[cfg(test)]
#[path = "status_animation_tests.rs"]
mod status_animation_tests;
pub mod svg_path;

pub mod right_click_area;
pub mod text_editor_context_menu;
#[cfg(test)]
mod text_editor_context_menu_tests;
pub mod text_editor_key_repeat;
pub mod text_editor_scroll_panel;
pub mod text_input_blur;

#[cfg(test)]
mod right_click_area_tests;
pub mod toast;

pub mod tab_overflow;
pub mod tab_panes;
pub mod tooltip;

#[cfg(test)]
mod desktop_split_02_tests;

#[cfg(test)]
mod desktop_split_18_tests;

pub mod agent_icons;
pub mod icons;

pub mod selectable_text;

pub mod settings_navigation;

#[cfg(test)]
mod host_module_38_tests;

pub mod todo_panel;

#[cfg(test)]
mod host_module_41_tests;

#[cfg(test)]
mod host_module_39_locale_tests;
