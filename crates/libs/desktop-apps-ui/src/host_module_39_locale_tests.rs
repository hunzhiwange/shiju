use desktop_i18n::I18n;
use config_ui::DesktopLocale;

#[test]
fn desktop_gettext_area_14_launch_error_metadata_rejects_stale_generation() {
    use desktop_app_launch::{ShijuAppLaunchState, ShijuAppsState};
    let source = "当前账户没有已启用的 IAM API 密钥";
    let mut state = ShijuAppsState::default();
    state.launch = ShijuAppLaunchState::Error {
        generation: 7,
        installation_id: "raw/%n".into(),
        message: source.into(),
    };
    state.launch_feedback =
        Some((7, source.into(), desktop_skill_hub::SkillHubError::localized(source, vec![])));
    assert_eq!(
        state.render_launch_error(source, I18n::new(DesktopLocale::English)),
        "No enabled IAM API keys for this account"
    );
    assert_eq!(
        state.render_launch_error(source, I18n::new(DesktopLocale::TraditionalChinese)),
        "目前帳戶沒有已啟用的 IAM API 金鑰"
    );
    state.launch_feedback =
        Some((6, source.into(), desktop_skill_hub::SkillHubError::localized(source, vec![])));
    assert_eq!(state.render_launch_error(source, I18n::new(DesktopLocale::English)), source);
    let raw = "服务错误/%n/%s/中文";
    assert_eq!(state.render_launch_error(raw, I18n::new(DesktopLocale::English)), raw);
}


#[test]
fn desktop_gettext_apps_visible_copy() {
    use crate::diagnostics::model_panel;
    use DesktopLocale::*;
    let task = "raw/task/%s/中文";
    let correlation = "raw-correlation/%n/繁體";
    for (locale, task_title, correlation_title) in [
        (SimplifiedChinese, "任务：", "关联："),
        (English, "Task: ", "Correlation: "),
        (TraditionalChinese, "任務：", "關聯："),
    ] {
        let i18n = I18n::new(locale);
        let label = model_panel::job_label(i18n, task, correlation);
        assert_eq!(label, format!("{task_title}{task} · {correlation_title}{correlation}"));
    }
}

#[test]
fn desktop_gettext_apps_feedback_keeps_raw_service_data() {
    use desktop_i18n::format::Message;
    let mut notice = None;
    let _: iced::Task<()> = crate::error(&mut notice, "请先连接应用服务");
    let Some(crate::Notice::Error(message)) = notice.take() else { panic!("missing product feedback") };
    assert_eq!(message.render(I18n::new(DesktopLocale::English)).unwrap(), "Connect to the app service first");
    let raw = "服务数据/%s/%n/原样".to_owned();
    let _: iced::Task<()> = crate::error(&mut notice, raw.clone());
    let Some(crate::Notice::Error(Message::Literal(value))) = notice.take() else { panic!("raw data became a template") };
    assert_eq!(value, raw);
}
