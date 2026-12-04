use super::I18n;
use config_ui::DesktopLocale;

#[test]
fn acp_model_source_feedback_localizes_gateway_rejections() {
    let source = "此 ACP 不支持所选连接的模型协议，请更换模型或连接";
    let error = format!("gateway request failed: 400 Bad Request {}", serde_json::json!({
        "error": source,
    }));
    let feedback = super::input::feedback(&error);
    assert_eq!(feedback.render(I18n::new(DesktopLocale::SimplifiedChinese)).unwrap(), source);
    assert_eq!(
        feedback.render(I18n::new(DesktopLocale::TraditionalChinese)).unwrap(),
        "此 ACP 代理程式不支援所選連線的模型協定，請更換模型或連線。"
    );
    assert_eq!(
        feedback.render(I18n::new(DesktopLocale::English)).unwrap(),
        "This ACP agent does not support the selected connection's model protocol. Choose another model or connection."
    );
    let unrelated = "gateway request failed: 400 Bad Request {\"error\":\"unrecognized\"}";
    assert_eq!(
        super::input::feedback(unrelated).render(I18n::new(DesktopLocale::English)).unwrap(),
        unrelated
    );
}

#[test]
fn desktop_gettext_area_8_cached_exploration_counts_switch_without_reparsing() {
    let counts = super::chat::ExploreCounts { reads: 2, searches: 1, listings: 0, others: 0 };
    assert_eq!(counts.render(I18n::new(DesktopLocale::SimplifiedChinese)), "2 次读取，1 次搜索");
    assert_eq!(counts.render(I18n::new(DesktopLocale::TraditionalChinese)), "2 次讀取，1 次搜尋");
    assert_eq!(counts.render(I18n::new(DesktopLocale::English)), "2 reads，1 searches");
}

#[test]
fn desktop_gettext_area_8_cached_message_metadata_switches_zero_timestamp() {
    let source =
        super::chat::MessageMeta::Model { model: "raw/%n/%s".to_string(), time_ms: Some(0) };
    assert_eq!(source.render(I18n::new(DesktopLocale::English)), "raw/%n/%s · Just now");
    assert_eq!(source.render(I18n::new(DesktopLocale::TraditionalChinese)), "raw/%n/%s · 剛剛");
}

#[test]
fn message_metadata_uses_the_selected_timezone_across_midnight() {
    let source = super::chat::MessageMeta::Model {
        model: "model".to_string(),
        time_ms: Some(1_704_067_200_000),
    };
    let i18n = I18n::new(DesktopLocale::English);
    assert_eq!(
        source.render_in_timezone(i18n, runtime_time::zones::SHANGHAI),
        "model · 2024-01-01 08:00"
    );
    assert_eq!(
        source.render_in_timezone(i18n, runtime_time::zones::NEW_YORK),
        "model · 2023-12-31 19:00"
    );
}

#[test]
fn desktop_gettext_area_8_semantic_time_switches_locale() {
    let bucket = (1, 7);
    assert_eq!(
        super::chat::relative_time(I18n::new(DesktopLocale::English), bucket),
        "7 minutes ago"
    );
    assert_eq!(
        super::chat::relative_time(I18n::new(DesktopLocale::TraditionalChinese), bucket),
        "7 分鐘前"
    );
    assert_eq!(super::chat::elapsed(I18n::new(DesktopLocale::English), 125), "2m 5s");
    assert_eq!(super::chat::elapsed(I18n::new(DesktopLocale::SimplifiedChinese), 125), "2分 5秒");
}
