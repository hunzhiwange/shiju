use crate::app::config::SystemSettingsSection;
use crate::app::{App, Message};
use desktop_settings_appearance::general_update as domain;
use iced::Task;

use super::{GeneralSettingsMessage, SettingsMessage};

pub(super) fn update(app: &mut App, message: SettingsMessage) -> Task<Message> {
    let SettingsMessage::General(message) = message else {
        return Task::none();
    };

    match message {
        GeneralSettingsMessage::ShijuCloudToggled(enabled) => {
            if app.general_settings.shiju_cloud_saving
                || enabled == desktop_ui_controls::shiju_cloud_enabled()
            {
                return Task::none();
            }
            app.general_settings.shiju_cloud_saving = true;
            #[cfg(not(target_arch = "wasm32"))]
            app.note_startup_setting_edit("shiju_cloud_enabled");
            return Task::perform(
                domain::save_shiju_cloud(config_access(), enabled),
                move |result| {
                    Message::Settings(Box::new(SettingsMessage::General(
                        GeneralSettingsMessage::ShijuCloudSaved(enabled, result),
                    )))
                },
            );
        }
        GeneralSettingsMessage::ShijuCloudSaved(enabled, result) => {
            app.general_settings.shiju_cloud_saving = false;
            if let Err(error) = result {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "保存识矩云服务设置失败：%s",
                    vec![error.into()],
                );
            }
            desktop_ui_controls::set_shiju_cloud_enabled(enabled);
            return Task::none();
        }
        GeneralSettingsMessage::LaunchAtLoginToggled(enabled) => {
            if !domain::begin_launch_at_login(
                &mut app.lifecycle.launch_at_login_busy,
                !cfg!(target_arch = "wasm32"),
            ) {
                return Task::none();
            }
            return Task::perform(
                async move {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        tokio::task::spawn_blocking(move || {
                            crate::app::desktop_lifecycle::set_launch_at_login(enabled)
                        })
                        .await
                        .map_err(|err| err.to_string())?
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        crate::app::desktop_lifecycle::set_launch_at_login(enabled)
                    }
                },
                |result| {
                    Message::Settings(Box::new(SettingsMessage::General(
                        GeneralSettingsMessage::LaunchAtLoginSaved(result),
                    )))
                },
            );
        }
        GeneralSettingsMessage::LaunchAtLoginSaved(result) => {
            match domain::launch_at_login_saved(
                &mut app.lifecycle.launch_at_login,
                &mut app.lifecycle.launch_at_login_busy,
                result,
                true,
            ) {
                Ok(()) => {}
                Err(error) => {
                    let toast = app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "设置开机启动失败：%s",
                        vec![error.into()],
                    );
                    let refresh = Task::perform(
                        async {
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                tokio::task::spawn_blocking(
                                    crate::app::desktop_lifecycle::read_launch_at_login,
                                )
                                .await
                                .map_err(|err| err.to_string())?
                            }
                            #[cfg(target_arch = "wasm32")]
                            {
                                crate::app::desktop_lifecycle::read_launch_at_login()
                            }
                        },
                        |result| {
                            Message::Settings(Box::new(SettingsMessage::General(
                                GeneralSettingsMessage::LaunchAtLoginRefreshed(result),
                            )))
                        },
                    );
                    return Task::batch([toast, refresh]);
                }
            }
        }
        GeneralSettingsMessage::LaunchAtLoginRefreshed(result) => {
            if let Err(error) = domain::launch_at_login_saved(
                &mut app.lifecycle.launch_at_login,
                &mut app.lifecycle.launch_at_login_busy,
                result,
                false,
            ) {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "读取开机启动状态失败：%s",
                    vec![error.into()],
                );
            }
        }
        #[cfg(target_os = "macos")]
        GeneralSettingsMessage::McpLinkPreview(id) => {
            return crate::app::mcp_link_preview::handoff(app, id);
        }
        #[cfg(target_os = "macos")]
        GeneralSettingsMessage::McpLinkRejected(id) => {
            if crate::app::deep_links::acknowledge(id).is_err() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "无法拒绝 MCP 链接",
                    vec![],
                );
            }
        }
        #[cfg(target_os = "macos")]
        GeneralSettingsMessage::ProviderLinkRejected(id) => {
            if crate::app::deep_links::acknowledge(id).is_err() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "无法拒绝供应商链接",
                    vec![],
                );
            }
        }
        GeneralSettingsMessage::CloseToTrayToggled(enabled) => {
            if enabled
                && let Err(error) =
                    crate::app::desktop_lifecycle::ensure_tray(app.general_settings.desktop_locale)
            {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "无法启用托盘：%s",
                    vec![error.into()],
                );
            }
            if let Err(error) = crate::app::desktop_lifecycle::save_close_to_tray(enabled) {
                if !app.lifecycle.close_to_tray {
                    crate::app::desktop_lifecycle::remove_tray();
                }
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "保存关闭到托盘失败：%s",
                    vec![error.into()],
                );
            }
            app.lifecycle.close_to_tray = enabled;
            if !enabled {
                crate::app::desktop_lifecycle::remove_tray();
            }
        }
        #[cfg(any(unix, windows))]
        GeneralSettingsMessage::InstanceTick => {
            if app.shutdown_requested {
                return Task::none();
            }
            use crate::app::single_instance;

            let requests = single_instance::poll();
            let mut wake = !requests.is_empty();
            let mut unsupported = false;
            let mut receive_failed = false;
            for args in requests {
                match single_instance::receive_arguments(args) {
                    Ok(other) => unsupported |= other,
                    Err(_) => receive_failed = true,
                }
            }
            let window_requests = single_instance::take_window_open_requests();
            #[cfg(target_os = "macos")]
            {
                wake |= crate::app::deep_links::take_notification();
                if wake
                    && (desktop_platform::provider_link_preview::pending().is_some()
                        || desktop_platform::mcp_link_preview::pending().is_some())
                {
                    app.navigation_panels.show_settings = true;
                }
                wake |= crate::app::deep_links::take_reopen_request()
                    && app.lifecycle.close_to_tray
                    && app.main_window_id.is_none();
            }
            let files = if app.startup_state == crate::app::state::NativeStartupState::Ready {
                single_instance::take_open_files()
            } else {
                Vec::new()
            };
            let mut tasks = Vec::new();
            #[cfg(target_os = "macos")]
            if app.startup_state == crate::app::state::NativeStartupState::Ready
                && let Ok(links) = crate::app::deep_links::pending()
                && let Some((link_id, target)) = links.iter().find_map(|link| {
                    desktop_platform::session_link_id(&link.url).map(|id| (link.id, id))
                })
                && crate::app::deep_links::acknowledge(link_id).is_ok()
            {
                tasks.push(crate::app::session_actions::open_link(app, target.to_owned()));
            }
            for req in &window_requests {
                tasks.push(app.open_new_main_window(req.project.clone(), req.session.clone()));
            }
            if window_requests.is_empty() && (wake || !files.is_empty()) {
                tasks.push(app.reopen_main_window());
            }
            for path in files {
                if let Some(open) =
                    crate::app::workbench_projects::open_dropped_directory(app, &path)
                {
                    tasks.push(open);
                    continue;
                }
                tasks.push(crate::app::message::preview::update(
                    app,
                    crate::app::message::PreviewMessage::Open(path),
                ));
            }
            if receive_failed {
                tasks.push(app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "无法暂存启动请求",
                    vec![],
                ));
            } else if unsupported {
                tasks.push(app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "已唤醒主窗口；当前尚不支持启动参数",
                    vec![],
                ));
            }
            if !tasks.is_empty() {
                app.session_ui_projection
                    .prepare(desktop_session::session::ui_projection::ProjectionChange::All);
                app.request_window_redraw();
            }
            return Task::batch(tasks);
        }
        GeneralSettingsMessage::TrayProviderSwitch(id) => {
            return crate::app::desktop_lifecycle::tray_switch::start(app, id);
        }
        GeneralSettingsMessage::TrayProviderSwitched { scope, generation, id, result } => {
            return crate::app::desktop_lifecycle::tray_switch::finish(
                app, scope, generation, id, result,
            );
        }
        GeneralSettingsMessage::TrayTick => {
            if !app.lifecycle.close_to_tray {
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::desktop_lifecycle::refresh_tray_providers(app);
            let events = if app.shutdown_requested {
                Vec::new()
            } else {
                crate::app::desktop_lifecycle::poll_tray()
            };
            #[cfg(not(target_arch = "wasm32"))]
            if !app.shutdown_requested {
                crate::app::desktop_lifecycle::refresh_tray_chats(app);
            }
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::desktop_lifecycle::refresh_tray_state(
                app.general_settings.desktop_locale,
                app.shutdown_requested,
                cfg!(target_os = "macos") && app.main_window_id.is_none(),
            );
            return Task::batch(
                events.into_iter().map(|message| {
                    Task::done(Message::Settings(Box::new(SettingsMessage::General(message))))
                }),
            );
        }
        GeneralSettingsMessage::TrayNewChat => {
            return open_tray_shortcut(
                app,
                Message::View(Box::new(crate::app::message::ViewMessage::ProjectFileNewSession)),
                true,
            );
        }
        GeneralSettingsMessage::TraySearch => {
            return open_tray_shortcut(
                app,
                Message::Search(crate::app::message::search::SearchMessage::Open),
                false,
            );
        }
        GeneralSettingsMessage::TrayOpenChat { directory, id } => {
            #[cfg(not(target_arch = "wasm32"))]
            if crate::app::desktop_lifecycle::tray_chat_sessions(app)
                .any(|session| session.id == id && session.directory == directory)
            {
                return open_tray_shortcut(
                    app,
                    Message::Project(Box::new(
                        crate::app::message::ProjectMessage::OpenProjectSessionPressed(
                            directory, id,
                        ),
                    )),
                    true,
                );
            }
            #[cfg(target_arch = "wasm32")]
            let _ = (directory, id);
        }
        GeneralSettingsMessage::TrayCheckUpdate => {
            return open_tray_shortcut(
                app,
                Message::View(Box::new(crate::app::message::ViewMessage::OpenAppUpdateModal)),
                false,
            );
        }
        GeneralSettingsMessage::TrayOpenApp(id) => {
            if app.shutdown_requested {
                return Task::none();
            }
            use desktop_settings_agents::acp::{native_cli_app_id, third_party_agents};
            let key = third_party_agents(&app.acp_settings)
                .into_iter()
                .find(|key| native_cli_app_id(key) == Some(id))
                .map(str::to_owned);
            app.apps_catalog.selected_acp = key;
            app.apps_catalog.third_party_page =
                desktop_ui_controls::settings_navigation::ThirdPartyPage::Agents;
            app.usage_center.close();
            let page = crate::app::message::view::update(
                app,
                crate::app::message::ViewMessage::OpenThirdPartyAgents,
            );
            return Task::batch([app.reopen_main_window(), page]);
        }
        GeneralSettingsMessage::TrayShow => {
            return app.reopen_main_window();
        }
        GeneralSettingsMessage::TrayQuit => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let window_id = app.main_window_id;
                return crate::app::message::view::panel::shutdown(app, window_id);
            }
        }
        GeneralSettingsMessage::LocaleSelected(locale) => {
            let save = domain::select_locale(
                &mut app.general_settings.desktop_locale,
                &mut app.general_settings.desktop_locale_selected,
                &mut app.general_settings.desktop_locale_saving,
                locale,
            );
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::desktop_lifecycle::refresh_tray_locale(locale);
            #[cfg(target_os = "macos")]
            super::computer_control::refresh_permission_guide_locale(locale);
            #[cfg(not(target_arch = "wasm32"))]
            if let Err(error) = app.work_browser_controller.set_locale(locale) {
                tracing::warn!(%error, "failed to refresh browser locale");
            }
            #[cfg(not(target_arch = "wasm32"))]
            desktop_apps_ui::web::refresh_locale(&mut app.web_navigation, locale);
            #[cfg(not(target_arch = "wasm32"))]
            for runtime in app.session_state.session_runtime_states.values() {
                for panel in &runtime.mcp_app_panels {
                    panel.set_locale(locale);
                }
            }
            crate::app::i18n::editor::refresh(app);
            crate::apps::workflow::refresh_top_tab_title(app);
            crate::app::i18n::apps::refresh_hub_titles(app);
            crate::app::i18n::apps::refresh_builtin_titles(app);
            let viewing_task = app.task_board.task_board_viewing_logs.clone();
            crate::app::message::task_board::sync_task_logs_editor(app, viewing_task.as_ref());
            let chunks = app
                .chat_view
                .active_session_view_state
                .prepared_chat_ui_chunks
                .iter()
                .copied()
                .collect::<Vec<_>>();
            for chunk in chunks {
                app.invalidate_chat_ui_chunk(chunk);
            }
            app.chat_interaction.chat_explore_summary_animations.clear();
            super::cron::refresh_run_history_locale(app);
            if save {
                return save_locale(locale);
            }
        }
        GeneralSettingsMessage::LocaleSaved(locale, result) => {
            let save_again = domain::locale_saved(
                app.general_settings.desktop_locale,
                &mut app.general_settings.desktop_locale_saving,
                locale,
            );
            let feedback = match result {
                Ok(()) => Task::none(),
                Err(error) => app.show_error_toast(
                    crate::__!(
                        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
                        "保存失败：%s",
                        error
                    )
                    .expect("embedded save failure template has one string argument"),
                ),
            };
            if save_again {
                return Task::batch([feedback, save_locale(app.general_settings.desktop_locale)]);
            }
            return feedback;
        }
        GeneralSettingsMessage::TabSelected(tab) => {
            if domain::select_tab(
                &mut app.general_settings.general_settings_tab,
                &mut app.themes_settings.error,
                tab,
            ) {
                return Task::done(Message::Settings(Box::new(SettingsMessage::Themes(
                    super::ThemesMessage::Refresh,
                ))));
            }
        }
        GeneralSettingsMessage::TaskCompletionNotificationToggled(enabled) => {
            if !crate::app::desktop_notification::SUPPORTED {
                return Task::none();
            }
            let persist = domain::select_notification(
                &mut app.general_settings.task_completion_notification,
                &mut app.general_settings.task_completion_notification_saving,
                enabled,
            );
            #[cfg(not(target_arch = "wasm32"))]
            app.note_startup_setting_edit("task_completion_notification");
            let save =
                if persist { save_task_completion_notification(enabled) } else { Task::none() };
            let permission = if enabled {
                crate::app::desktop_notification::permission_task(
                    app.general_settings.desktop_locale,
                )
            } else {
                Task::none()
            };
            return Task::batch([save, permission]);
        }
        GeneralSettingsMessage::TaskCompletionNotificationPermissionChecked(result) => {
            if let Err(error) = result {
                let feedback = crate::app::desktop_notification::failure_feedback(app, error);
                let disable = update(
                    app,
                    SettingsMessage::General(
                        GeneralSettingsMessage::TaskCompletionNotificationToggled(false),
                    ),
                );
                return Task::batch([feedback, disable]);
            }
        }
        GeneralSettingsMessage::TaskCompletionNotificationSaved(enabled, result) => {
            let persist = domain::notification_saved(
                app.general_settings.task_completion_notification,
                &mut app.general_settings.task_completion_notification_saving,
                enabled,
            );
            let feedback = match result {
                Ok(()) => Task::none(),
                Err(_) => app.show_error_toast(
                    crate::app::i18n::I18n::new(app.general_settings.desktop_locale)
                        .__("保存通知设置失败，请重试。")
                        .to_owned(),
                ),
            };
            if persist {
                return Task::batch([
                    feedback,
                    save_task_completion_notification(
                        app.general_settings.task_completion_notification,
                    ),
                ]);
            }
            return feedback;
        }
        GeneralSettingsMessage::TestTaskCompletionNotification => {
            return crate::app::desktop_notification::completion_task(
                app.general_settings.desktop_locale,
            );
        }
        GeneralSettingsMessage::TaskCompletionNotificationSent(result) => {
            if let Err(error) = result {
                let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
                return crate::app::desktop_notification::failure_feedback(
                    app,
                    format!("{} {error}", i18n.__("系统通知发送失败。")),
                );
            }
        }
        GeneralSettingsMessage::TimezoneSelected(timezone) => {
            if !domain::select_timezone(&mut app.general_settings.chat_timezone, &timezone) {
                return Task::none();
            }

            desktop_settings_cron::update::cron::refresh_system_timezone(
                &mut app.cron_settings,
                app.general_settings.desktop_locale,
                app.general_settings.chat_timezone.parse().expect("validated system timezone"),
            );
            return app.save_system_settings_fields(
                SystemSettingsSection::Timezone,
                serde_json::Map::from_iter([("timezone".into(), timezone.into())]),
            );
        }
        GeneralSettingsMessage::VisualQualityModeSelected(mode) => {
            if app.appearance.visual_quality_mode == mode {
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            app.note_startup_setting_edit("visual_quality_mode");
            let supported = desktop_platform::window_backdrop::supports_native_backdrop();
            let pending_frosted = app.appearance.set_visual_quality_mode(mode, supported);
            let save = app.save_system_settings_fields(
                SystemSettingsSection::Theme,
                serde_json::Map::from_iter([(
                    "visual_quality_mode".into(),
                    serde_json::json!(mode),
                )]),
            );
            let sync = app.finish_appearance_runtime_sync(pending_frosted);
            return match (save.units(), sync.units()) {
                (_, 0) => save,
                (0, _) => sync,
                _ => Task::batch([save, sync]),
            };
        }
        GeneralSettingsMessage::WindowBackdropModeSelected(mode) => {
            if app.appearance.window_backdrop_mode == mode {
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            app.note_startup_setting_edit("window_backdrop_mode");
            let supported = desktop_platform::window_backdrop::supports_native_backdrop();
            let pending_frosted = app.appearance.set_window_backdrop_mode(mode, supported);
            let save = app.save_system_settings_fields(
                SystemSettingsSection::Theme,
                serde_json::Map::from_iter([(
                    "window_backdrop_mode".into(),
                    serde_json::json!(mode),
                )]),
            );
            let sync = app.finish_appearance_runtime_sync(pending_frosted);
            return match (save.units(), sync.units()) {
                (_, 0) => save,
                (0, _) => sync,
                _ => Task::batch([save, sync]),
            };
        }
        GeneralSettingsMessage::AmbientGlowToggled(enabled) => {
            if app.appearance.ambient_glow_enabled == enabled {
                return Task::none();
            }
            #[cfg(not(target_arch = "wasm32"))]
            app.note_startup_setting_edit("ambient_glow_enabled");
            let supported = desktop_platform::window_backdrop::supports_native_backdrop();
            let pending_frosted = app.appearance.set_ambient_glow_enabled(enabled, supported);
            let save = app.save_system_settings_fields(
                SystemSettingsSection::Theme,
                serde_json::Map::from_iter([(
                    "ambient_glow_enabled".into(),
                    serde_json::json!(enabled),
                )]),
            );
            let sync = app.finish_appearance_runtime_sync(pending_frosted);
            return match (save.units(), sync.units()) {
                (_, 0) => save,
                (0, _) => sync,
                _ => Task::batch([save, sync]),
            };
        }
    }
    Task::none()
}

fn open_tray_shortcut(app: &mut App, message: Message, opens_chat: bool) -> Task<Message> {
    if !app.lifecycle.close_to_tray || app.shutdown_requested {
        return Task::none();
    }
    if opens_chat {
        app.navigation_panels.show_system_settings = false;
    }
    app.search.dismiss();
    app.reopen_main_window().chain(Task::done(message))
}

#[cfg(test)]
#[path = "general_tests.rs"]
mod general_tests;

fn save_locale(locale: config_ui::DesktopLocale) -> Task<Message> {
    Task::perform(
        desktop_settings_appearance::general_update::save_locale(config_access(), locale),
        move |result| {
            Message::Settings(Box::new(SettingsMessage::General(GeneralSettingsMessage::LocaleSaved(
                locale, result,
            ))))
        },
    )
}

fn save_task_completion_notification(enabled: bool) -> Task<Message> {
    Task::perform(
        desktop_settings_appearance::general_update::save_task_completion_notification(
            config_access(),
            enabled,
        ),
        move |result| {
            Message::Settings(Box::new(SettingsMessage::General(
                GeneralSettingsMessage::TaskCompletionNotificationSaved(enabled, result),
            )))
        },
    )
}

pub(super) fn config_access() -> desktop_config::ConfigAccess {
    crate::app::config::config_access()
}
