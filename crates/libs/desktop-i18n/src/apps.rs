use super::I18n;
use config_ui::DesktopLocale;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GitWorkbenchTab {
    #[default]
    Combined,
    Changes,
    Files,
}

impl GitWorkbenchTab {
    pub const ALL: [Self; 3] = [Self::Combined, Self::Changes, Self::Files];

    pub fn id(self) -> &'static str {
        match self {
            Self::Combined => "git_workbench",
            Self::Changes => "git_changes",
            Self::Files => "file_tree",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Combined => "Git 工作台",
            Self::Changes => "Git 变更",
            Self::Files => "文件树",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.id() == id)
    }
}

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
        "新建聊天" => "new chat",
        "终端" => "terminal",
        "用量" => "usage",
        "文件" => "file",
        "备忘录" => "memos",
        "便签" => "sticky notes",
        "项目管理" => "projects",
        "添加网址" => "add_url",
        "知识库" => "knowledge",
        "工作流" => "workflow",
        "任务编排" => "workflow_manager 工作流预览",
        "任务池" => "task_board task pool",
        "智能体" => "agents",
        "第三方 ACP" => "acp",
        "MCP" => "mcp",
        "插件" => "plugins",
        "通道" => "channels",
        "定时任务" => "cron scheduled tasks",
        "运行记录" => "cron_history run history",
        "定时任务配置" => "cron_config",
        "调度器" => "scheduler",
        "员工排程" => "employee_schedules",
        "专家" => "experts",
        "连接器" => "connectors",
        "技能" => "skills 推荐",
        "识矩知识库" => "shiju_knowledge",
        "识矩技能" => "shiju_skills 技能广场",
        "识矩应用" => "shiju_apps 应用广场",
        "数字员工" => "digital_employees 工作台",
        "任务看板" => "employee_board",
        "任务中心" => "employee_tasks",
        "私有员工" => "private_employees",
        "共享员工" => "shared_employees",
        "工作流程" => "employee_workflows",
        "下载记录" => "downloads",
        "SkillHub" => "skillhub",
        "技能套件" => "skill_bundles",
        "本地技能" => "local_skills",
        "我安装的技能" => "installed_skills",
        "我创建的技能" => "created_skills",
        "我收藏的应用" => "favorite_apps",
        "应用商店" => "app_store",
        "我创建的应用" => "created_apps",
        "状态库" => "status_catalog",
        "第三方会话" => "third_party_sessions",
        "第三方智能体" => "third_party_agents",
        "我的工作台" => "cli_workbench",
        "文件编辑器" => "file_editor",
        _ => GitWorkbenchTab::ALL
            .into_iter()
            .find(|tab| tab.title() == source)
            .map(GitWorkbenchTab::id)
            .unwrap_or(source),
    };
    query.is_empty()
        || [source, i18n.__(source), identifier]
            .iter()
            .any(|value| value.to_lowercase().contains(&query))
}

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
