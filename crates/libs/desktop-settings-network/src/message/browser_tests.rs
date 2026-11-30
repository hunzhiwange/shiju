// 验证浏览器设置的列表解析、后端规范化与超时边界。
// 测试夹具围绕目标分支构造可控状态；跨模块行为由对应集成测试负责。

use super::*;
use crate::state::BrowserSettingsState;

fn app() -> BrowserSettingsState { BrowserSettingsState::default() }

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。
#[test]
fn parse_csv_lines_trims_mixed_separators_and_discards_empty_values() {
    assert_eq!(
        parse_csv_lines(" example.com, ,api.example.com\n\n*.example.org, "),
        vec!["example.com", "api.example.com", "*.example.org"]
    );
    assert!(parse_csv_lines(" , \n  ,").is_empty());
}

#[test]
fn normalize_browser_open_accepts_supported_aliases_and_defaults_unknown_values() {
    for input in ["new_window", " NEW-WINDOW "] {
        assert_eq!(normalize_browser_open(input), "new_window", "input: {input}");
    }
    for input in ["new_tab", " New-Tab "] {
        assert_eq!(normalize_browser_open(input), "new_tab", "input: {input}");
    }
    for input in ["", "same_tab", "???"] {
        assert_eq!(normalize_browser_open(input), "new_tab", "input: {input}");
    }
}

#[test]
fn normalize_backend_accepts_supported_aliases_and_defaults_unknown_values() {
    for input in ["native", " RUST-NATIVE "] {
        assert_eq!(normalize_backend(input), "native", "input: {input}");
    }
    assert_eq!(normalize_backend(" Computer-Use "), "computer_use");
    assert_eq!(normalize_backend(" AUTO "), "auto");
    for input in ["", "agent_browser", "unexpected"] {
        assert_eq!(normalize_backend(input), "agent_browser", "input: {input}");
    }
}

#[test]
fn parse_timeout_ms_applies_default_and_accepts_positive_boundaries() {
    assert_eq!(parse_timeout_ms("").unwrap(), 15_000);
    assert_eq!(parse_timeout_ms("   ").unwrap(), 15_000);
    assert_eq!(parse_timeout_ms(" 1 ").unwrap(), 1);
    assert_eq!(parse_timeout_ms(&u64::MAX.to_string()).unwrap(), u64::MAX);
}

#[test]
fn parse_timeout_ms_rejects_zero_non_numbers_and_overflow() {
    assert_eq!(parse_timeout_ms("0").unwrap_err(), "computer_use.timeout_ms 必须大于 0");
    for input in ["-1", "1.5", "not-a-number", "18446744073709551616"] {
        assert_eq!(
            parse_timeout_ms(input).unwrap_err(),
            "computer_use.timeout_ms 必须是正整数",
            "input: {input}"
        );
    }
}

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。
#[test]
fn parse_optional_i64_handles_blank_signed_boundaries_and_field_errors() {
    assert_eq!(parse_optional_i64("  ", "coordinate").unwrap(), None);
    assert_eq!(parse_optional_i64(" -42 ", "coordinate").unwrap(), Some(-42));
    assert_eq!(parse_optional_i64(&i64::MIN.to_string(), "coordinate").unwrap(), Some(i64::MIN));
    assert_eq!(parse_optional_i64(&i64::MAX.to_string(), "coordinate").unwrap(), Some(i64::MAX));
    assert_eq!(
        parse_optional_i64("nope", "computer_use.max_coordinate_x").unwrap_err(),
        "computer_use.max_coordinate_x 必须是整数"
    );
}



#[test]
fn refresh_only_clears_the_browser_save_error() {
    let mut app = app();
    app.allowed_domains_input = "example.com".to_string();
    app.backend = "computer_use".to_string();
    app.save_error = Some("old error".to_string());

    let _ = update(&mut app, BrowserMessage::Refresh);

    assert_eq!(app.allowed_domains_input, "example.com");
    assert_eq!(app.backend, "computer_use");
    assert!(app.save_error.is_none());
}

#[test]
fn allowed_domains_change_keeps_editor_and_input_in_sync() {
    let mut app = app();
    let value = " example.com,\napi.example.com ";

    let _ = update(
        &mut app,
        BrowserMessage::AllowedDomainsChanged(value.to_string()),
    );

    assert_eq!(app.allowed_domains_input, value);
    assert_eq!(app.allowed_domains_editor.text(), value);
    assert!(app.save_error.is_none());
}

#[test]
fn allowed_domain_tags_persist_membership_changes_only() {
    use desktop_ui_controls::system_settings_common::tag_editor::DelimitedTagEdit;

    let mut app = app();
    app.allowed_domains_input = "old.example".into();
    app.save_error = Some("keep".to_string());

    assert!(matches!(update(
        &mut app,
        BrowserMessage::AllowedDomainsEdited(DelimitedTagEdit::DraftChanged(
            "new.example, old.example\n*.extra.example".into(),
        )),
    ), Effect::None));
    assert_eq!(app.allowed_domains_input, "old.example");
    assert_eq!(app.save_error.as_deref(), Some("keep"));

    assert!(matches!(update(
        &mut app, BrowserMessage::AllowedDomainsEdited(DelimitedTagEdit::Add),
    ), Effect::Persist(_)));
    assert_eq!(app.allowed_domains_input, "old.example\nnew.example\n*.extra.example");
    assert!(app.allowed_domains_draft.is_empty());
    assert!(app.save_error.is_none());

    assert!(matches!(update(
        &mut app, BrowserMessage::AllowedDomainsEdited(DelimitedTagEdit::Remove(1)),
    ), Effect::Persist(_)));
    assert_eq!(app.allowed_domains_input, "old.example\n*.extra.example");
}

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。
#[test]
fn update_normalizes_browser_open_and_backend_values() {
    let mut app = app();

    let _ = update(
        &mut app,
        BrowserMessage::BrowserOpenChanged(" New-Window ".to_string()),
    );
    let _ = update(
        &mut app,
        BrowserMessage::BackendChanged(" RUST-NATIVE ".to_string()),
    );

    assert_eq!(app.browser_open, "new_window");
    assert_eq!(app.backend, "native");
    assert!(app.save_error.is_none());
}

#[test]
fn update_applies_all_non_numeric_browser_fields() {
    let mut app = app();

    let messages = [
        BrowserMessage::EnabledToggled(true),
        BrowserMessage::SessionNameChanged(" session ".to_string()),
        BrowserMessage::NativeHeadlessToggled(false),
        BrowserMessage::NativeWebdriverUrlChanged(" http://webdriver.example ".to_string()),
        BrowserMessage::NativeChromePathChanged(" /opt/chrome ".to_string()),
        BrowserMessage::ComputerUseEndpointChanged(" http://computer-use.example ".to_string()),
        BrowserMessage::ComputerUseApiKeyChanged(" secret-placeholder ".to_string()),
        BrowserMessage::ComputerUseAllowRemoteEndpointToggled(true),
        BrowserMessage::ComputerUseWindowAllowlistChanged(" Terminal, Browser ".to_string()),
    ];
    for message in messages {
        let _ = update(&mut app, message);
    }

    assert!(app.enabled);
    assert_eq!(app.session_name_input, " session ");
    assert!(!app.native_headless);
    assert_eq!(app.native_webdriver_url, " http://webdriver.example ");
    assert_eq!(app.native_chrome_path_input, " /opt/chrome ");
    assert_eq!(app.computer_use_endpoint, " http://computer-use.example ");
    assert_eq!(app.computer_use_api_key_input, " secret-placeholder ");
    assert!(app.computer_use_allow_remote_endpoint);
    assert_eq!(app.computer_use_window_allowlist_input, " Terminal, Browser ");
    assert!(app.save_error.is_none());
}

#[test]
fn update_accepts_valid_timeout_and_signed_coordinate_inputs() {
    let mut app = app();

    let _ = update(
        &mut app,
        BrowserMessage::ComputerUseTimeoutMsChanged(" 5000 ".to_string()),
    );
    let _ = update(
        &mut app,
        BrowserMessage::ComputerUseMaxCoordinateXChanged(
            "-1".to_string(),
        ),
    );
    let _ = update(
        &mut app,
        BrowserMessage::ComputerUseMaxCoordinateYChanged(
            "4096".to_string(),
        ),
    );

    assert_eq!(app.computer_use_timeout_ms_input, " 5000 ");
    assert_eq!(app.computer_use_max_coordinate_x_input, "-1");
    assert_eq!(app.computer_use_max_coordinate_y_input, "4096");
    assert!(app.save_error.is_none());
}

#[test]
fn update_reports_timeout_and_coordinate_validation_errors() {
    let mut timeout_app = app();
    let _ = update(
        &mut timeout_app,
        BrowserMessage::ComputerUseTimeoutMsChanged("0".to_string()),
    );
    assert_eq!(
        timeout_app.save_error.as_deref(),
        Some("computer_use.timeout_ms 必须大于 0")
    );

    let mut x_app = app();
    let _ = update(
        &mut x_app,
        BrowserMessage::ComputerUseMaxCoordinateXChanged("x".to_string()),
    );
    assert_eq!(
        x_app.save_error.as_deref(),
        Some("computer_use.max_coordinate_x 必须是整数")
    );

    let mut y_app = app();
    let _ = update(
        &mut y_app,
        BrowserMessage::ComputerUseMaxCoordinateYChanged("y".to_string()),
    );
    assert_eq!(
        y_app.save_error.as_deref(),
        Some("computer_use.max_coordinate_y 必须是整数")
    );
}

#[test]
fn browser_config_accepts_blank_defaultable_and_optional_fields() {
    let mut app = app();
    app.allowed_domains_input = " ,\n ".to_string();
    app.browser_open = "unknown".to_string();
    app.session_name_input = "  ".to_string();
    app.backend = "unknown".to_string();
    app.native_webdriver_url = "  ".to_string();
    app.native_chrome_path_input = "  ".to_string();
    app.computer_use_endpoint = "  ".to_string();
    app.computer_use_api_key_input = "  ".to_string();
    app.computer_use_timeout_ms_input = "  ".to_string();
    app.computer_use_window_allowlist_input = " ,\n ".to_string();
    app.computer_use_max_coordinate_x_input = "  ".to_string();
    app.computer_use_max_coordinate_y_input = "  ".to_string();

    assert!(browser_config(&app).is_ok());
}

// 提交与删除：覆盖保存、安装或移除操作前后的状态衔接。
// 这里关注校验、任务载荷和结果反馈，不绑定底层实现。
#[test]
fn browser_config_accepts_explicit_optional_fields() {
    let mut app = app();
    app.allowed_domains_input = "example.com, api.example.com".to_string();
    app.browser_open = "new-tab".to_string();
    app.session_name_input = " session ".to_string();
    app.backend = "computer-use".to_string();
    app.native_webdriver_url = " http://webdriver.example ".to_string();
    app.native_chrome_path_input = " /opt/chrome ".to_string();
    app.computer_use_endpoint = " http://computer-use.example ".to_string();
    app.computer_use_api_key_input = " key-placeholder ".to_string();
    app.computer_use_timeout_ms_input = "30000".to_string();
    app.computer_use_window_allowlist_input = "Terminal, Browser".to_string();
    app.computer_use_max_coordinate_x_input = "1920".to_string();
    app.computer_use_max_coordinate_y_input = "1080".to_string();

    assert!(browser_config(&app).is_ok());
}

#[test]
fn browser_install_releases_busy_state_on_failure() {
    let mut app = app();
    app.save_error = Some("existing validation error".into());
    let _ = update(&mut app, BrowserMessage::Install);
    assert!(app.installing);
    assert!(app.save_error.is_some());
    let _ = update(
        &mut app,
        BrowserMessage::InstallCompleted(Err("fixture failure".into())),
    );
    assert!(!app.installing);
}
