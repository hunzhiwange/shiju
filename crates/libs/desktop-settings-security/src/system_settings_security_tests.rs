//! 验证安全设置的 Docker 开关、输入边界和帮助浮层。

use super::*;
use crate::security_state::{SecurityListKind, SecuritySettingsTab};
use crate::security_message::Message;
use iced::Element;
use iced::widget::{slider, text};

const SOURCE: &str = concat!(include_str!("system_settings_security.rs"), include_str!("security_controls.rs"));

struct Fixture { security_settings: SecuritySettingsState, app_theme: iced::Theme, desktop_locale: config_ui::DesktopLocale }
impl Fixture {
 fn inputs(&self) -> SecurityView<'_> { SecurityView { security_settings: &self.security_settings, app_theme: &self.app_theme, desktop_locale: self.desktop_locale, last_copied_code_hash: None, help_text: |title, body, _, _| iced::widget::column![text(title),text(body)].into() } }
}
fn test_app() -> Fixture { Fixture { security_settings: Default::default(), app_theme: iced::Theme::Light, desktop_locale: config_ui::DesktopLocale::SimplifiedChinese } }

fn keep_element(element: Element<'_, Message>) {
    std::hint::black_box(element);
}

fn source_declares_symbol(name: &str) -> bool {
    let needles = [
        format!("fn {name}"),
        format!("pub fn {name}"),
        format!("struct {name}"),
        format!("pub struct {name}"),
        format!("enum {name}"),
        format!("pub enum {name}"),
        format!("type {name}"),
        format!("pub type {name}"),
        format!("const {name}"),
        format!("pub const {name}"),
        format!("static {name}"),
        format!("pub static {name}"),
        format!("impl {name}"),
    ];

    needles.iter().any(|needle| SOURCE.contains(needle))
}

#[test]
fn common_rows_accept_security_controls() {
    let app = test_app();
    let field: Element<'_, Message> = field_row("Docker", "", text("开启"));
    let input: Element<'_, Message> = text_row(
        &app.inputs(),
        "审计日志路径",
        "指定审计日志文件。",
        "audit.log",
        "audit.log",
        |_| Message::None,
    );
    let checkbox: Element<'_, Message> =
        bool_row("审计日志", "记录安全事件。", true, "开启", |_| {
            Message::None
        });
    let numeric: Element<'_, Message> = slider_row(
        &app.inputs(),
        "最大内存",
        "限制执行进程可使用的最大内存。",
        slider(32.0..=65_536.0, 512.0, |_| Message::None),
        "512 MB",
    );

    drop(field);
    drop(input);
    drop(checkbox);
    drop(numeric);
}

#[test]
fn view_builds_default_disabled_docker_and_threshold_states() {
    let mut app = test_app();
    keep_element(view(&app.inputs()));

    app.security_settings.sandbox_enabled = false;
    app.security_settings.resources_memory_monitoring = false;
    app.security_settings.audit_enabled = false;
    app.security_settings.syscall_anomaly_enabled = false;
    app.security_settings.syscall_anomaly_strict_mode = true;
    keep_element(view(&app.inputs()));

    app.security_settings.sandbox_enabled = true;
    app.security_settings.resources_max_memory_mb = 65_536;
    app.security_settings.resources_max_cpu_time_seconds = 3600;
    app.security_settings.resources_max_subprocesses = 10_000;
    app.security_settings.audit_log_path = "logs/security-audit.log".to_string();
    app.security_settings.audit_max_size_mb = 10_000;
    app.security_settings.audit_sign_events = true;
        vec!["example.com".to_string(), "api.internal".to_string()];
        vec!["payments".to_string(), "admin".to_string()];
    app.security_settings.syscall_anomaly_alert_on_unknown_syscall = false;
    app.security_settings.syscall_anomaly_max_denied_events_per_minute = 10_000;
    app.security_settings.syscall_anomaly_max_total_events_per_minute = 100_000;
    app.security_settings.syscall_anomaly_max_alerts_per_minute = 10_000;
    app.security_settings.syscall_anomaly_alert_cooldown_secs = 3600;
    app.security_settings.syscall_anomaly_log_path = "logs/syscall-anomalies.log".to_string();
    app.security_settings.syscall_anomaly_baseline_syscalls =
        vec!["read".to_string(), "write".to_string(), "openat".to_string()];
    keep_element(view(&app.inputs()));
}

#[test]
fn security_save_error_banner_follows_tabs() {
    let mut app = test_app();
    assert_eq!(view(&app.inputs()).as_widget().children().len(), 2);

    app.security_settings.save_error = Some("security save failed".to_string());
    assert_eq!(view(&app.inputs()).as_widget().children().len(), 3);
}

#[test]
fn view_builds_each_security_tab_and_unicode_list_items() {
    let mut app = test_app();

    for tab in [
        SecuritySettingsTab::Bash,
        SecuritySettingsTab::SandboxAndResources,
        SecuritySettingsTab::Audit,
        SecuritySettingsTab::Syscall,
    ] {
        app.security_settings.active_tab = tab;
        keep_element(view(&app.inputs()));
    }

    assert!(!SOURCE.contains("Font::MONOSPACE"));
}

#[test]
fn list_editor_builds_bounded_scrolling_saved_items() {
    let items = vec!["read".to_string(), "write".to_string(), "中文调用".to_string()];

    let app = test_app();
    keep_element(list_editor(
        &app.inputs(),
        SecurityListKind::SyscallAnomalyBaselineSyscalls,
        "系统调用基线",
        "说明",
        "例如 openat",
        &items,
        "",
        None,
    ));

    assert!(include_str!("security_controls.rs").contains("TagEditor::new"));
}

#[test]
fn overlays_return_base_dialog_or_help_modal() {
    let mut app = test_app();
    keep_element(view_overlays(&app.inputs(), text("dialog").into()));

    app.security_settings.show_help_modal = true;
    keep_element(view_overlays(&app.inputs(), text("dialog").into()));
}

#[test]
fn system_settings_security_tests_keep_planned_coverage_targets() {
    for name in [
        "field_row",
        "text_row",
        "list_editor",
        "bool_row",
        "slider_row",
        "view",
        "view_overlays",
    ] {
        assert!(source_declares_symbol(name), "expected source to declare coverage target {name}");
    }
}

#[test]
fn desktop_gettext_settings_visible_copy() {
    use config_ui::DesktopLocale::{English, SimplifiedChinese, TraditionalChinese};
    for (locale, heading) in [
        (SimplifiedChinese, "命令安全"),
        (English, "Command security"),
        (TraditionalChinese, "命令安全"),
    ] {
        let mut fixture = test_app();
        fixture.desktop_locale = locale;
        fixture.security_settings.active_tab = SecuritySettingsTab::SandboxAndResources;
        fixture.security_settings.sandbox_enabled = true;
        assert_eq!(security_tab_label(locale, SecuritySettingsTab::Bash), heading);
        keep_element(view(&fixture.inputs()));
        let diagnostic = "HTTP 503 / 私有/%n/%s";
        let source = format!("电脑操控请求失败：{diagnostic}。请刷新后重试。");
        let message = desktop_i18n::settings::message(desktop_i18n::I18n::new(locale), &source);
        assert!(message.contains(diagnostic));
        assert_eq!(message.starts_with("Computer control request failed:"), locale == English);
    }
}
