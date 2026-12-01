//! 识矩应用领域状态导出与桌面辅助程序路径适配。
pub(crate) mod preview;

pub(crate) use desktop_app_launch::{
    ShijuAppLaunchState, ShijuAppsState,
};

pub(crate) fn launch_embedded_shiju_app(
    target: &gateway_shiju_app::ShijuAppLaunchDto,
    expected_installation_id: &str,
    locale: config_ui::DesktopLocale,
) -> Result<std::process::Child, crate::app::skill_hub::SkillHubError> {
    desktop_app_launch::launch_embedded_shiju_app(
        &crate::app::webview_runtime::webview_helper_candidates(),
        target,
        expected_installation_id,
        locale,
    )
}

#[cfg(test)]
pub(crate) use desktop_app_launch::ShijuAppsLoadState;
#[cfg(test)]
pub(crate) use desktop_app_launch::ShijuAppsTab;
