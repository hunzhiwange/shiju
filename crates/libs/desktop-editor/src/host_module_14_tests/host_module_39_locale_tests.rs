use desktop_i18n::I18n;
use config_ui::DesktopLocale;

#[test]
fn desktop_gettext_area_16_preview_loading_and_failure_switch_at_display_time() {
    use crate::preview::message::PreviewMessage;
    let mut state = super::fixture::Fixture::default();
    let path = "/tmp/原始%s.txt";
    state.tab(PreviewMessage::Open(path.into()));
    assert_eq!(
        state.preview_messages[path].render(I18n::new(DesktopLocale::English)).unwrap(),
        "Loading…"
    );
    for (reason, expected) in [
        (
            "Binary file cannot be read as text: 工作簿1.xlsx",
            [
                "此文件类型暂不支持预览",
                "目前不支援預覽此檔案類型",
                "Preview is unavailable for this file type",
            ],
        ),
        (
            "Invalid or unsupported text encoding: 原始%s.txt",
            [
                "无法识别此文件的文本编码",
                "無法辨識此檔案的文字編碼",
                "This file’s text encoding could not be recognized",
            ],
        ),
        (
            "服务器/%s/%n/原始",
            ["无法预览文件", "無法預覽檔案", "Could not preview this file"],
        ),
    ] {
        let error = format!(
            "gateway request failed: 400 Bad Request {}",
            serde_json::json!({ "error": reason })
        );
        state.tab(PreviewMessage::OpenFailed { path: path.into(), error });
        let locales = [
            DesktopLocale::SimplifiedChinese,
            DesktopLocale::TraditionalChinese,
            DesktopLocale::English,
        ];
        for (locale, label) in locales.into_iter().zip(expected) {
            assert_eq!(state.preview_messages[path].render(I18n::new(locale)).unwrap(), label);
        }
    }
}
