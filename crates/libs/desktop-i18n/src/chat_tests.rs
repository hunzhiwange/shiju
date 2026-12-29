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

#[test]
fn change_card_locales_cover_scopes_counts_and_read_only_feedback() {
    use super::chat::changed_files;
    let en = I18n::new(DesktopLocale::English);
    let tw = I18n::new(DesktopLocale::TraditionalChinese);
    assert_eq!(changed_files(en, 1), "1 file changed");
    assert_eq!(changed_files(en, 4), "4 files changed");
    assert_eq!(changed_files(tw, 2), "已變更 2 個檔案");
    assert_eq!(changed_files(I18n::new(DesktopLocale::SimplifiedChinese), 2), "已变更 2 个文件");
    for (key, english, traditional) in [
        ("本轮", "This turn", "本輪"),
        ("本轮变更", "Changes this turn", "本輪變更"),
        ("本次会话", "This session", "本次工作階段"),
        ("仅显示部分变更", "Some changes may be missing", "僅顯示部分變更"),
        ("变更加载失败", "Failed to load changes", "變更載入失敗"),
        ("变更详情不可用", "Change details unavailable", "無法取得變更詳細資料"),
    ] {
        assert_eq!(en.__(key), english);
        assert_eq!(tw.__(key), traditional);
    }
}

#[test]
fn collab_03_catalog_covers_labels_and_templates() {
    use super::{catalog::parse_catalog, chat, input};
    use std::collections::BTreeSet;

    let en = parse_catalog(include_str!("locales/en.json")).unwrap();
    let tw = parse_catalog(include_str!("locales/zh-TW.json")).unwrap();
    for table in [
        chat::COLLABORATION_STATUSES,
        chat::COLLABORATION_PHASES,
        chat::COLLABORATION_ACTIONS,
        input::COLLABORATION_ERRORS,
    ] {
        let mut codes = BTreeSet::new();
        for &(code, _) in table {
            assert!(!code.is_empty() && codes.insert(code), "{code}");
        }
    }
    for key in chat::COLLABORATION_STATUSES
        .iter()
        .chain(chat::COLLABORATION_PHASES)
        .chain(chat::COLLABORATION_ACTIONS)
        .chain(input::COLLABORATION_ERRORS)
        .map(|&(_, key)| key)
        .chain([
            "智能体",
            "文件",
            "技能",
            "点名智能体 %s",
            "移除智能体 %s",
            "停止本次协作",
            "打开子会话",
            "查看本轮详情",
            "查看协作历史",
            "展开协作证据",
            "收起协作证据",
            "请求模型",
            "实际模型",
            "退回原因",
            "协作状态未知",
            "%s · 第 %u 次尝试",
            "%s · 第 %u 次尝试 · %s",
        ])
    {
        assert!(
            !key.trim().is_empty() && !en[key].trim().is_empty() && !tw[key].trim().is_empty(),
            "{key}"
        );
    }
}

#[test]
fn collab_03_execution_and_delivery_are_distinct() {
    use super::chat::collaboration_status;
    for (locale, failed, unverified, unknown) in [
        (DesktopLocale::SimplifiedChinese, "执行失败", "尚未验证", "协作状态未知"),
        (DesktopLocale::TraditionalChinese, "執行失敗", "尚未驗證", "協作狀態未知"),
        (
            DesktopLocale::English,
            "Execution failed",
            "Not yet verified",
            "Unknown collaboration status",
        ),
    ] {
        let label = |code| collaboration_status(I18n::new(locale), code);
        assert_eq!(label("failed"), failed);
        assert_eq!(label("unverified"), unverified);
        for code in ["", "已验收", "future_status"] {
            assert_eq!(label(code), unknown);
        }
        assert_eq!(label("accepted"), I18n::new(locale).__("已受理"));
        assert_eq!(label("delivery_accepted"), I18n::new(locale).__("已验收"));
        let stages = [
            "draft",
            "delivered",
            "succeeded",
            "unverified",
            "verified",
            "accepted",
            "delivery_accepted",
            "ready_to_try",
        ];
        let labels = stages.map(label);
        assert!(!labels.contains(&unknown));
        assert_eq!(
            labels.into_iter().collect::<std::collections::BTreeSet<_>>().len(),
            stages.len()
        );
    }
}

#[test]
fn collab_03_parameters_stay_literal_and_in_order() {
    use super::{chat::collaboration_attempt, input};
    for (locale, attempt, mention, remove) in [
        (DesktopLocale::SimplifiedChinese, "第 12 次尝试", "点名智能体", "移除智能体"),
        (DesktopLocale::TraditionalChinese, "第 12 次嘗試", "點名智慧體", "移除智慧體"),
        (DesktopLocale::English, "Attempt 12", "Mention agent", "Remove agent"),
    ] {
        let i18n = I18n::new(locale);
        let role = "执行失败";
        assert_eq!(input::mention_agent(i18n, role), format!("{mention} {role}"));
        assert_eq!(input::remove_agent_mention(i18n, role), format!("{remove} {role}"));
        assert_eq!(collaboration_attempt(i18n, role, 12, "  "), format!("{role} · {attempt}"));
        assert_eq!(
            collaboration_attempt(i18n, role, 12, "已验收 %s 50%"),
            format!("{role} · {attempt} · 已验收 %s 50%")
        );
        assert!(input::collaboration_error("执行失败").is_none());
        for &(code, key) in input::COLLABORATION_ERRORS {
            assert_eq!(
                input::collaboration_error(code).unwrap().render(i18n).unwrap(),
                i18n.__(key)
            );
        }
    }
}

#[test]
fn collab_42_short_labels_and_untrusted_names() {
    use super::{chat, input};
    for (locale, expected) in [
        (DesktopLocale::SimplifiedChinese, ["待审批", "已修订", "已实现，尚未验证", "已验收"]),
        (DesktopLocale::TraditionalChinese, ["待審批", "已修訂", "已實作，尚未驗證", "已驗收"]),
        (
            DesktopLocale::English,
            ["Awaiting approval", "Revised", "Implemented, unverified", "Accepted"],
        ),
    ] {
        let i = I18n::new(locale);
        assert_eq!(
            ["awaiting_approval", "revised", "implemented_unverified", "delivery_accepted"]
                .map(|c| chat::collaboration_status(i, c)),
            expected
        );
        let name = format!("{}%s\n\x1b[2J", "星".repeat(128));
        for label in [
            input::mention_agent(i, &name),
            input::remove_agent_mention(i, &name),
            chat::collaboration_attempt(i, &name, 2, "\u{2028}chat.collaboration"),
        ] {
            assert!(!label.chars().any(char::is_control));
            assert!(!label.contains('\u{2028}'));
            assert!(label.contains("%s"));
        }
        assert_eq!(
            input::collaboration_feedback(i, "private detail"),
            i.__("协作请求失败，请查看运行详情")
        );
        assert_eq!(input::collaboration_feedback(i, "approval_timeout"), i.__("协作审批超时"));
    }
}
