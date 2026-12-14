use super::I18n;
use config_ui::DesktopLocale;

#[test]
fn desktop_gettext_area_11_uses_chinese_keys() {
    for (locale, expected) in [
        (DesktopLocale::SimplifiedChinese, "暂存完成"),
        (DesktopLocale::TraditionalChinese, "暫存完成"),
        (DesktopLocale::English, "Staging complete"),
    ] {
        assert_eq!(I18n::new(locale).__("暂存完成"), expected);
    }
}

#[test]
fn desktop_gettext_area_11_comment_range_switches_language() {
    assert_eq!(
        super::git::comment_range(I18n::new(DesktopLocale::English), 1, 3, false),
        "Commenting on new lines 2-4"
    );
    assert_eq!(
        super::git::comment_range(I18n::new(DesktopLocale::TraditionalChinese), 1, 1, true),
        "正在評論 舊行 2"
    );
}

#[test]
fn git_remote_errors_explain_divergence_and_preserve_conflict_paths() {
    let error = |reason| {
        super::git::remote_error(format!(
            "gateway request failed: 400 Bad Request {}",
            serde_json::json!({ "error": reason })
        ))
    };
    let en = I18n::new(DesktopLocale::English);
    let old = error("本地与远端分支已分叉，无法快进拉取，请先处理分叉");
    assert!(old.render(en).contains("fast-forward"));
    let conflict = error("拉取存在合并冲突，请手动合并远端分支。冲突示例：示例/%s.rs");
    assert_eq!(
        conflict.render(en),
        "Merge the upstream branch manually. Conflicts include 示例/%s.rs"
    );
    assert_eq!(error("other %s").render(en), "other %s");
}
