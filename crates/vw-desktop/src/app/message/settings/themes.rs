use super::SettingsMessage;
use crate::app::message::view::theme::save_selection;
use crate::app::{App, Message};
use desktop_settings_appearance::system_settings_themes::update::{self as domain, Effect};
use iced::Task;

pub(super) fn toast_kind(kind: domain::ToastKind) -> crate::app::state::ToastKind {
    match kind {
        domain::ToastKind::Success => crate::app::state::ToastKind::Success,
        domain::ToastKind::Warning => crate::app::state::ToastKind::Warning,
        domain::ToastKind::Error => crate::app::state::ToastKind::Error,
    }
}
pub fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    let SettingsMessage::Themes(message) = message else {
        return Task::none();
    };
    let scheme = app.appearance.selected_scheme();
    let previous_frosted_rev = app.themes_settings.frosted_cache_revision;
    let mut inputs = domain::Update {
        themes_settings: &mut app.themes_settings,
        active_custom_theme_id: &mut app.appearance.active_custom_theme_id,
        active_theme_skin: &mut app.appearance.active_theme_skin,
        app_theme: &mut app.appearance.app_theme,
        effects: Vec::new(),
    };
    let task = domain::update(&mut inputs, message)
        .map(|message| Message::Settings(Box::new(SettingsMessage::Themes(message))));
    let effects = std::mem::take(&mut inputs.effects);
    let frosted_cache_bumped = app.themes_settings.frosted_cache_revision != previous_frosted_rev;
    if frosted_cache_bumped {
        desktop_theme::clear_frosted_memory_cache();
        app.appearance.frosted_wallpaper = None;
    }
    let mut synced_runtime = false;
    let mut tasks = vec![task];
    for effect in effects {
        match effect {
            Effect::SampleScreenColor(target) => {
                tasks.push(crate::app::components::color_picker::sample_screen_color(move |hex| {
                    Message::Settings(Box::new(SettingsMessage::Themes(
                        super::ThemesMessage::ScreenColorSelected(target, hex),
                    )))
                }));
            }
            Effect::ApplyTheme => {
                app.appearance.color_scheme = Some(scheme);
                app.appearance.adapt_selected_theme();
                tasks.push(save_selection(app));
                synced_runtime = true;
            }
            Effect::SelectScheme { key, scheme } => {
                let key = key.unwrap_or_else(|| app.appearance.theme_key());
                if app.appearance.apply_app_theme(
                    &key,
                    Some(scheme),
                    desktop_theme::theme_store_from_home().as_ref(),
                ) {
                    tasks.push(save_selection(app));
                    synced_runtime = true;
                } else {
                    tasks.push(app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "无法切换外观，请刷新主题画廊后重试。",
                        vec![],
                    ));
                }
            }
            Effect::Toast(kind, source, mut arguments) => {
                if source.contains("失败") {
                    if let Some(desktop_i18n::format::Argument::Text(error)) = arguments.last_mut()
                    {
                        *error = desktop_i18n::settings::message(
                            desktop_i18n::I18n::new(app.general_settings.desktop_locale),
                            error,
                        );
                    }
                }
                tasks.push(app.show_localized_toast(toast_kind(kind), &source, arguments));
            }
        }
    }
    if frosted_cache_bumped && !synced_runtime {
        let sync = app.sync_appearance_runtime();
        if sync.units() > 0 {
            tasks.push(sync);
        }
    }
    Task::batch(tasks)
}
