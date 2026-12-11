//! App navigation search keeps source labels and stable identifiers searchable.
use super::I18n;
use config_ui::DesktopLocale;

pub fn app_catalog_label(locale: DesktopLocale) -> &'static str {
    match locale {
        DesktopLocale::SimplifiedChinese => "应用",
        DesktopLocale::TraditionalChinese => "應用",
        DesktopLocale::English => "Apps",
    }
}

pub fn acp_install_availability(supported: bool, unavailable_reason: Option<&str>) -> &str {
    if supported {
        "网关支持一键安装"
    } else {
        unavailable_reason.unwrap_or("网关不提供一键安装")
    }
}

pub fn matches_navigation(i18n: I18n, source: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let identifier = match source {
        "终端" => "terminal",
        "用量" => "usage",
        "文件" => "file",
        "项目管理" => "projects",
        "添加网址" => "add_url",
        "知识库" => "knowledge",
        "工作流" => "workflow",
        "任务编排" => "workflow_manager",
        "第三方智能体" => "third_party_agents",
        "我的工作台" => "cli_workbench",
        "Git 工作台" => "git_workbench",
        "文件编辑器" => "file_editor",
        _ => source,
    };
    query.is_empty()
        || [source, i18n.__(source), identifier]
            .iter()
            .any(|value| value.to_lowercase().contains(&query))
}

/// Refresh known built-in labels using the identifiers supplied by their domains.
pub fn refresh_hub_titles<'a>(
    i18n: I18n,
    tabs: impl IntoIterator<Item = (&'a str, &'a mut String)>,
    sources: &[(&str, &str)],
) {
    for (id, title) in tabs {
        if let Some((_, source)) = sources.iter().find(|(key, _)| *key == id) {
            *title = i18n.__(source).to_owned();
        }
    }
}
