// Shared by all windows of the desktop client. This controls visibility only.
static SHIJU_CLOUD_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn shiju_cloud_enabled() -> bool {
    SHIJU_CLOUD_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_shiju_cloud_enabled(enabled: bool) {
    SHIJU_CLOUD_ENABLED.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub mod animated_switch;
pub mod animated_text;
pub mod color_picker;
pub mod code_copy;
pub mod mermaid;
pub mod employee_desk;
pub mod system_settings_common;
pub mod number_input;
pub mod overlays;
pub mod status_animation;

#[cfg(test)]
#[path = "status_animation_tests.rs"]
mod status_animation_tests;
pub mod svg_path;
pub mod single_line_label;
pub mod composer_icons;

pub mod text_editor_context_menu;
pub mod text_editor_key_repeat;
pub mod text_editor_scroll_panel;
pub mod text_input_blur;
pub mod right_click_area;
#[cfg(test)] mod text_editor_context_menu_tests;

pub mod toast;
#[cfg(test)]
mod right_click_area_tests;

pub mod tooltip;
pub mod tab_overflow;

#[cfg(test)]
mod desktop_split_02_tests;

#[cfg(test)]
mod desktop_split_18_tests;

pub mod icons;
pub mod agent_icons;

pub mod selectable_text;

pub mod settings_navigation;

#[cfg(test)]
mod host_module_38_tests;

pub mod todo_panel;


#[cfg(test)]
mod host_module_41_tests;

#[cfg(test)]
mod host_module_39_locale_tests;
