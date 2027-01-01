use config_ui::{
    AppSystemSettingsConfig, DesktopLocale, QuickMessageConfig, VisualQualityMode,
    WindowBackdropMode,
};
use desktop_config::ConfigAccess;

pub async fn save_locale(access: ConfigAccess, locale: DesktopLocale) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| system.desktop_locale = locale)
        .await
}
pub async fn save_shiju_cloud(access: ConfigAccess, enabled: bool) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| {
            system.shiju_cloud_enabled = enabled
        })
        .await
}

pub async fn save_task_completion_notification(
    access: ConfigAccess,
    enabled: bool,
) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| {
            system.task_completion_notification = enabled
        })
        .await
}
pub async fn save_quick_messages(
    access: ConfigAccess,
    items: Vec<QuickMessageConfig>,
) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| system.quick_messages = items)
        .await
}

pub fn apply_visual_quality_mode_to_config(
    system: &mut AppSystemSettingsConfig,
    mode: VisualQualityMode,
) {
    system.visual_quality_mode = mode;
}

pub fn apply_window_backdrop_mode_to_config(
    system: &mut AppSystemSettingsConfig,
    mode: WindowBackdropMode,
) {
    system.window_backdrop_mode = mode;
}

pub fn apply_ambient_glow_to_config(system: &mut AppSystemSettingsConfig, enabled: bool) {
    system.ambient_glow_enabled = enabled;
}

pub async fn save_visual_quality_mode(
    access: ConfigAccess,
    mode: VisualQualityMode,
) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| {
            apply_visual_quality_mode_to_config(system, mode);
        })
        .await
}

pub async fn save_window_backdrop_mode(
    access: ConfigAccess,
    mode: WindowBackdropMode,
) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| {
            apply_window_backdrop_mode_to_config(system, mode);
        })
        .await
}

pub async fn save_ambient_glow_enabled(access: ConfigAccess, enabled: bool) -> Result<(), String> {
    access
        .update_system_settings_config_result_async(move |system| {
            apply_ambient_glow_to_config(system, enabled);
        })
        .await
}

pub fn select_visual_quality_mode(
    current: &mut VisualQualityMode,
    mode: VisualQualityMode,
) -> bool {
    if *current == mode {
        return false;
    }
    *current = mode;
    true
}

pub fn select_window_backdrop_mode(
    current: &mut WindowBackdropMode,
    mode: WindowBackdropMode,
) -> bool {
    if *current == mode {
        return false;
    }
    *current = mode;
    true
}

pub fn toggle_ambient_glow(current: &mut bool, enabled: bool) -> bool {
    if *current == enabled {
        return false;
    }
    *current = enabled;
    true
}

pub fn select_tab(
    current: &mut desktop_ui_controls::settings_navigation::GeneralSettingsTab,
    error: &mut Option<String>,
    tab: desktop_ui_controls::settings_navigation::GeneralSettingsTab,
) -> bool {
    *current = tab;
    if tab == desktop_ui_controls::settings_navigation::GeneralSettingsTab::Themes {
        *error = None;
        true
    } else {
        false
    }
}
pub fn select_timezone(current: &mut String, timezone: &str) -> bool {
    if !config_ui::timezone_options().contains(&timezone) {
        return false;
    }
    *current = timezone.to_owned();
    true
}
pub fn select_locale(
    current: &mut DesktopLocale,
    selected: &mut bool,
    saving: &mut bool,
    locale: DesktopLocale,
) -> bool {
    *current = locale;
    *selected = true;
    if *saving {
        false
    } else {
        *saving = true;
        true
    }
}
pub fn locale_saved(current: DesktopLocale, saving: &mut bool, saved: DesktopLocale) -> bool {
    *saving = current != saved;
    *saving
}
pub fn begin_launch_at_login(busy: &mut bool, supported: bool) -> bool {
    if *busy || !supported {
        return false;
    }
    *busy = true;
    true
}
pub fn launch_at_login_saved(
    current: &mut bool,
    busy: &mut bool,
    result: Result<bool, String>,
    refresh_on_error: bool,
) -> Result<(), String> {
    *busy = false;
    match result {
        Ok(enabled) => {
            *current = enabled;
            Ok(())
        }
        Err(error) => {
            *busy = refresh_on_error;
            Err(error)
        }
    }
}

pub fn select_notification(current: &mut bool, saving: &mut bool, enabled: bool) -> bool {
    *current = enabled;
    if *saving {
        false
    } else {
        *saving = true;
        true
    }
}
pub fn notification_saved(current: bool, saving: &mut bool, saved: bool) -> bool {
    *saving = current != saved;
    *saving
}
