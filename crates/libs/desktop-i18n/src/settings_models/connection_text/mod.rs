//! Connection settings use Chinese source keys.
use config_ui::DesktopLocale;
pub fn text(locale: DesktopLocale, source: &str) -> &str {
    crate::I18n::new(locale).__(source)
}

pub fn method_label(locale: DesktopLocale, label: &str) -> &str {
    match label {
        "Continue with ChatGPT" => text(locale, "使用 ChatGPT 继续"),
        "Poe browser login" => text(locale, "Poe 浏览器登录"),
        "Kimi Code API key" => text(locale, "Kimi Code 套餐 API 密钥"),
        "API key" => text(locale, "API 密钥"),
        "Existing managed account" => text(locale, "已有托管账号"),
        "Codex browser (legacy)" => text(locale, "Codex 浏览器登录（旧版）"),
        "Codex device code (legacy)" => text(locale, "Codex 设备码登录（旧版）"),
        _ => label,
    }
}
