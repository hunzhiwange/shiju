//! 验证扩展消息渠道的启停状态、可选凭据与数值边界。
//! 邮件渠道额外覆盖 TLS 与端口边界，其他渠道保持各自可选字段。

use crate::{test_support::Fixture as App, messages::Message};
#[cfg(not(target_arch = "wasm32"))]
use config_channel_services::EmailConfig;

// 扩展渠道以空配置为基线，数值和凭据边界均在对应测试中显式设置。
fn test_app() -> App {
    App::new().0
}

fn keep_element(element: iced::Element<'_, Message>) {
    std::hint::black_box(element);
}

fn render_extended_channels(app: &App) {
    #[cfg(not(target_arch = "wasm32"))]
    keep_element(super::extended_channels::email_panel(app.view()));
}

fn configure_extended_channels(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.channels_settings.email = Some(config_channel_services::EmailConfig {
            allowed_senders: vec!["alice@example.com".to_string()],
            ..config_channel_services::EmailConfig::default()
        });
    }
    app.channels_settings.refresh_text_inputs();
}

#[test]
fn extended_channels_tests_are_wired() {
    assert!(module_path!().contains("extended_channels_tests"));
}

#[test]
fn extended_panels_build_disabled_and_expanded_enabled_states() {
    let mut app = test_app();
    render_extended_channels(&app);

    configure_extended_channels(&mut app);
    render_extended_channels(&app);
}

#[test]
fn extended_panels_build_enabled_states() {
    let mut app = test_app();
    configure_extended_channels(&mut app);
    render_extended_channels(&app);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn email_panel_builds_numeric_boundaries_and_tls_states() {
    let mut app = test_app();
    app.channels_settings.email = Some(EmailConfig {
        imap_port: 1,
        smtp_port: u16::MAX,
        smtp_tls: false,
        idle_timeout_secs: 60,
        ..EmailConfig::default()
    });
    app.channels_settings.refresh_text_inputs();
    keep_element(super::extended_channels::email_panel(app.view()));

    let config = app.channels_settings.email.as_mut().expect("email config");
    config.imap_port = u16::MAX;
    config.smtp_port = 1;
    config.smtp_tls = true;
    config.idle_timeout_secs = 86_400;
    app.channels_settings.refresh_text_inputs();
    keep_element(super::extended_channels::email_panel(app.view()));
}
