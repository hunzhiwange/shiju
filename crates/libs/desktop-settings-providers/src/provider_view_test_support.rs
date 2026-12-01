use crate::provider_state::ProviderSettingsState;
pub struct Fixture { pub provider_settings: ProviderSettingsState, pub desktop_locale: config_ui::DesktopLocale, pub app_theme: iced::Theme }
impl Fixture { pub fn new() -> (Self, ()) { (Self { provider_settings: ProviderSettingsState::default(), desktop_locale: config_ui::DesktopLocale::default(), app_theme: iced::Theme::Dark }, ()) } }
pub fn style(app: &Fixture) -> crate::view_style::ViewStyle<'_> { crate::view_style::ViewStyle { locale: app.desktop_locale, theme: &app.app_theme, help_text: |_, description, _, _| iced::widget::text(description).into() } }

pub fn api_key_method(provider_id: &str) -> model_types::ProviderConnectionMethod {
    model_types::ProviderConnectionMethod {
        provider_id: provider_id.to_string(),
        method_id: "api-key".into(),
        label: "API key".into(),
        kind: model_types::ProviderConnectionKind::ApiKey,
        trusted_login_hosts: Vec::new(),
        required_fields: Vec::new(),
        capabilities: Vec::new(),
    }
}
