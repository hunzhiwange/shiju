use serde::{Deserialize, Serialize};

pub const PROJECT_RESOURCE_TABS_PREF_KEY: &str = "project_resource_tabs";

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectResourceTab {
    New,
    Chat,
    TaskBoard {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    Page { page: ResourcePage },
    Knowledge,
    WorkflowTool,
    ThirdPartyAgents,
    CliWorkbench,
    GitWorkbench,
    GitChanges,
    FileTree,
    Browser { url: url::Url },
    Terminal,
    Usage,
    Memos,
    Stickies,
    File { path: String },
}

impl ProjectResourceTab {
    pub fn from_preference(value: &serde_json::Value) -> Option<Self> {
        Self::deserialize(value).ok()?.sanitized()
    }

    pub fn sanitized(self) -> Option<Self> {
        match self {
            Self::TaskBoard { project: Some(ref path) }
                if path.trim().is_empty() || path.contains('\0') => None,
            Self::Browser { mut url } => {
                if !matches!(url.scheme(), "http" | "https")
                    || !url.has_host()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return None;
                }
                url.set_query(None);
                url.set_fragment(None);
                Some(Self::Browser { url })
            }
            Self::File { ref path }
                if path.contains(['\0', '\\'])
                    || path.as_bytes().get(1) == Some(&b':')
                    || path.split('/').any(|part| matches!(part, "" | "." | "..")) =>
            {
                None
            }
            tab => Some(tab),
        }
    }
}

/// Stable page identifiers shared by panel tabs and the main window layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourcePage {
    Agents,
    Acp,
    Mcp,
    Plugins,
    Channels,
    Cron,
    CronHistory,
    CronConfig,
    Scheduler,
    EmployeeSchedules,
    Experts,
    Connectors,
    Skills,
    SkillHub,
    SkillBundles,
    LocalSkills,
    ShijuKnowledge,
    ShijuSkills,
    InstalledSkills,
    CreatedSkills,
    ShijuApps,
    FavoriteApps,
    AppStore,
    CreatedApps,
    DigitalEmployees,
    EmployeeBoard,
    EmployeeTasks,
    PrivateEmployees,
    SharedEmployees,
    EmployeeWorkflows,
    WorkflowManager,
    StatusCatalog,
    ThirdPartySessions,
    Downloads,
}
