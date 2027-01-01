use crate::app::{App, Message};
use crate::app::message::SettingsMessage;
use crate::app::state::ToastKind;
use iced::Task;
pub(crate) use desktop_settings_security::computer_control_update::Event;
#[cfg(target_os = "macos")]
#[path = "computer_control_permission_guide.rs"]
mod permission_guide;

pub(crate) fn message(event: Event) -> Message { Message::Settings(Box::new(SettingsMessage::ComputerControl(event))) }
pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    #[cfg(target_os = "macos")]
    if let Some(guide) = match &event {
        Event::OpenNativePermissionGuide { screen_recording: false } => Some(permission_guide::Guide::Accessibility),
        Event::OpenNativePermissionGuide { screen_recording: true } => Some(permission_guide::Guide::ScreenRecording),
        Event::OpenAcpPermissionGuide => Some(permission_guide::Guide::AcpAccessibility),
        _ => None,
    } {
        if !endpoint.is_loopback() {
            return app.show_toast(ToastKind::Error, desktop_i18n::I18n::new(app.general_settings.desktop_locale).__("请在运行网关的 Mac 上打开系统设置"));
        }
        if let Err(error) = permission_guide::show(desktop_i18n::I18n::new(app.general_settings.desktop_locale), guide) {
            return app.show_toast(ToastKind::Error, desktop_i18n::settings::message(desktop_i18n::I18n::new(app.general_settings.desktop_locale), &error));
        }
        return Task::none();
    }
    #[cfg(target_os = "macos")]
    if matches!(&event, Event::Refresh | Event::ManageClose) {
        permission_guide::close();
    }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(
        &event,
        Event::CopyNativeInstallPath
            | Event::NativeInstallPathCopied { .. }
            | Event::ClearNativeInstallPathCopy { .. }
            | Event::RevealNativeInstallPath
            | Event::NativeInstallPathRevealed { .. }
    ) {
        return update_native_install_path(app, &endpoint, event);
    }
    let (task, notice) = desktop_settings_security::computer_control_update::update(
        &mut app.computer_control_settings, &endpoint, event);
    let toast = match notice {
        Some(desktop_settings_security::computer_control_update::Notice::Error(value)) => app.show_toast(ToastKind::Error, desktop_i18n::settings::message(desktop_i18n::I18n::new(app.general_settings.desktop_locale), &value)),
        Some(desktop_settings_security::computer_control_update::Notice::Success(value)) => app.show_toast(ToastKind::Success, desktop_i18n::settings::message(desktop_i18n::I18n::new(app.general_settings.desktop_locale), &value)),
        None => Task::none(),
    };
    Task::batch([task.map(message), toast])
}

#[cfg(not(target_arch = "wasm32"))]
fn update_native_install_path(
    app: &mut App,
    endpoint: &gateway_endpoint::GatewayEndpoint,
    event: Event,
) -> Task<Message> {
    use crate::app::message::{after, write_native_clipboard};
    use desktop_settings_security::computer_control_state::{ControlIdentity, NativeInstallPathCopy};

    let state = &mut app.computer_control_settings;
    if !endpoint.is_loopback()
        || state.identity.as_ref() != Some(&ControlIdentity::from_endpoint(endpoint))
    {
        return Task::none();
    }
    let Some(install) = &state.native_install else {
        return Task::none();
    };

    match event {
        Event::CopyNativeInstallPath
            if !state.busy() && state.native_install_path_copy == NativeInstallPathCopy::Idle =>
        {
            let started_at = std::time::Instant::now();
            state.native_install_path_copy = NativeInstallPathCopy::Copying(started_at);
            write_native_clipboard(install.app_path.clone()).map(move |result| {
                message(Event::NativeInstallPathCopied { started_at, success: result.is_ok() })
            })
        }
        Event::NativeInstallPathCopied { started_at, success }
            if state.native_install_path_copy == NativeInstallPathCopy::Copying(started_at) =>
        {
            if success {
                state.native_install_path_copy = NativeInstallPathCopy::Copied(started_at);
                after(
                    std::time::Duration::from_secs(2),
                    message(Event::ClearNativeInstallPathCopy { started_at }),
                )
            } else {
                state.native_install_path_copy = NativeInstallPathCopy::Idle;
                app.show_localized_toast(
                    ToastKind::Error,
                    "复制失败：系统剪贴板不可用或访问被拒绝",
                    vec![],
                )
            }
        }
        Event::ClearNativeInstallPathCopy { started_at }
            if state.native_install_path_copy == NativeInstallPathCopy::Copied(started_at) =>
        {
            state.native_install_path_copy = NativeInstallPathCopy::Idle;
            Task::none()
        }
        Event::RevealNativeInstallPath if !state.busy() => {
            let generation = state.generation;
            let path = install.app_path.clone();
            let endpoint = endpoint.clone();
            Task::perform(
                async move {
                    desktop_config::config_file_manager::reveal_gateway_path(&endpoint, &path).await
                },
                move |result| {
                    message(Event::NativeInstallPathRevealed { generation, success: result.is_ok() })
                },
            )
        }
        Event::NativeInstallPathRevealed { generation, success: false }
            if generation == state.generation =>
        {
            app.show_localized_toast(ToastKind::Error, "无法在文件夹中显示文件", vec![])
        }
        _ => Task::none(),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn refresh_permission_guide_locale(locale: config_ui::DesktopLocale) {
    permission_guide::refresh_locale(desktop_i18n::I18n::new(locale));
}
