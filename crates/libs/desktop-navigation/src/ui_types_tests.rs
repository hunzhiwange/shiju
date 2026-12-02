//! 公共界面类型测试，验证设置标签、屏幕枚举及稳定展示文案。
//! 枚举全集只包含当前支持入口，已移除页面不得通过旧变体重新暴露。

#[test]
fn settings_tab_display_labels_are_stable() {
    assert_eq!(super::SettingsTab::Settings.to_string(), "设置");
    assert_eq!(super::SettingsTab::SettingsJson.to_string(), "JSON配置");
    assert_eq!(super::SettingsTab::Files.to_string(), "文件管理器");
    assert_eq!(super::SettingsTab::Projects.to_string(), "项目管理器");
    assert_eq!(super::SettingsTab::Sessions.to_string(), "历史会话");
}

#[test]
fn settings_tab_all_keeps_primary_tabs_only() {
    assert_eq!(
        super::SettingsTab::all(),
        [super::SettingsTab::Settings, super::SettingsTab::Files, super::SettingsTab::Projects]
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn screen_variants_exclude_removed_apps() {
    fn screen_name(screen: super::Screen) -> &'static str {
        match screen {
            super::Screen::Home => "Home",
            super::Screen::Project => "Project",
            super::Screen::Preview => "Preview",
            super::Screen::Apps => "Apps",
            super::Screen::CliWorkbench => "CliWorkbench",
            super::Screen::AppTerminal => "AppTerminal",
            super::Screen::ProjectTerminal => "ProjectTerminal",
            #[cfg(not(target_arch = "wasm32"))]
            super::Screen::GitWorkbench => "GitWorkbench",
            super::Screen::Usage => "Usage",
            super::Screen::Knowledge => "Knowledge",
            super::Screen::WorkflowTool => "WorkflowTool",
            super::Screen::WorkflowManager => "WorkflowManager",
            super::Screen::ThirdPartyAgents => "ThirdPartyAgents",
            super::Screen::AgentManagement(_) => "AgentManagement",
            super::Screen::Projects => "Projects",
            super::Screen::Cron => "Cron",
            super::Screen::TaskBoard => "TaskBoard",
            super::Screen::ShijuApps => "ShijuApps",
            super::Screen::ShijuSkills => "ShijuSkills",
            super::Screen::ExpertHub => "ExpertHub",
            super::Screen::DigitalEmployees => "DigitalEmployees",
        }
    }

    let screens = [
        super::Screen::Home,
        super::Screen::Project,
        super::Screen::Preview,
        super::Screen::Apps,
        super::Screen::CliWorkbench,
        super::Screen::AppTerminal,
        super::Screen::ProjectTerminal,
        #[cfg(not(target_arch = "wasm32"))]
        super::Screen::GitWorkbench,
        super::Screen::Usage,
        super::Screen::Knowledge,
        super::Screen::WorkflowTool,
        super::Screen::WorkflowManager,
        super::Screen::TaskBoard,
        super::Screen::Cron,
        super::Screen::AgentManagement(desktop_ui_controls::settings_navigation::AgentManagementPage::Agents),
        super::Screen::Projects,
        super::Screen::ShijuApps,
        super::Screen::ShijuSkills,
        super::Screen::ExpertHub,
    ];

    assert!(!screens.iter().map(|screen| screen_name(*screen)).any(|name| name == "Design"));
}
