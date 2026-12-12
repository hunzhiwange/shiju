use serde::{Deserialize, Serialize};

use vw_api_app_identity::AppId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectProfileScope {
    Claude,
    #[serde(rename = "claude-desktop")]
    ClaudeDesktop,
    Codex,
}

impl ProjectProfileScope {
    pub const ALL: [Self; 3] = [Self::Claude, Self::ClaudeDesktop, Self::Codex];

    pub fn app_id(self) -> AppId {
        match self {
            Self::Claude => AppId::Claude,
            Self::ClaudeDesktop => AppId::ClaudeDesktop,
            Self::Codex => AppId::Codex,
        }
    }

    pub fn for_app(app: AppId) -> Option<Self> {
        match app {
            AppId::Claude => Some(Self::Claude),
            AppId::ClaudeDesktop => Some(Self::ClaudeDesktop),
            AppId::Codex => Some(Self::Codex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectProfilePerApp<T: Default> {
    pub claude: T,
    #[serde(rename = "claude-desktop")]
    pub claude_desktop: T,
    pub codex: T,
}

impl<T: Default> ProjectProfilePerApp<T> {
    pub fn get(&self, scope: ProjectProfileScope) -> &T {
        match scope {
            ProjectProfileScope::Claude => &self.claude,
            ProjectProfileScope::ClaudeDesktop => &self.claude_desktop,
            ProjectProfileScope::Codex => &self.codex,
        }
    }

    pub fn get_mut(&mut self, scope: ProjectProfileScope) -> &mut T {
        match scope {
            ProjectProfileScope::Claude => &mut self.claude,
            ProjectProfileScope::ClaudeDesktop => &mut self.claude_desktop,
            ProjectProfileScope::Codex => &mut self.codex,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectProfileSkillRef {
    pub installation_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectProfilePayload {
    pub providers: ProjectProfilePerApp<Option<String>>,
    pub mcp: ProjectProfilePerApp<Option<Vec<String>>>,
    pub skills: ProjectProfilePerApp<Option<Vec<ProjectProfileSkillRef>>>,
}

impl ProjectProfilePayload {
    pub fn scope_captured(&self, scope: ProjectProfileScope) -> bool {
        self.providers.get(scope).is_some()
            || self.mcp.get(scope).is_some()
            || self.skills.get(scope).is_some()
    }

    pub fn merge_scope_from(&mut self, other: &Self, scope: ProjectProfileScope) {
        *self.providers.get_mut(scope) = other.providers.get(scope).clone();
        *self.mcp.get_mut(scope) = other.mcp.get(scope).clone();
        *self.skills.get_mut(scope) = other.skills.get(scope).clone();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectProfileId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectProfile {
    pub id: ProjectProfileId,
    pub name: String,
    pub version: u64,
    #[serde(default)]
    pub updated_at: Option<i64>,
    pub payload: ProjectProfilePayload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectProfileCategory {
    Provider,
    Mcp,
    Skill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectProfileItemStatus {
    Succeeded,
    Missing,
    Conflict,
    Denied,
    Failed,
    Cancelled,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectProfileItemResult {
    pub category: ProjectProfileCategory,
    pub reference_id: Option<String>,
    pub status: ProjectProfileItemStatus,
    pub reason_code: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectProfileApplyStatus {
    Applied,
    Partial,
    Uncaptured,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectProfileApplyResult {
    pub profile_id: ProjectProfileId,
    pub group: ProjectProfileScope,
    pub selected: bool,
    pub status: ProjectProfileApplyStatus,
    pub items: Vec<ProjectProfileItemResult>,
}

#[cfg(test)]
mod project_profiles_tests;
