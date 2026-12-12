use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillMarketEnvelope<T> {
    pub code: i32,
    pub data: T,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSourceDto {
    pub source: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SkillMarketSkillLocatorDto {
    pub source: String,
    pub namespace: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SkillMarketCoordinateDto {
    #[serde(flatten)]
    pub locator: SkillMarketSkillLocatorDto,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillMarketInstallTargetDto {
    VibeWindow,
    AgentSkills,
    Codex,
    WorkBuddy,
    ClaudeCode,
    OpenCode,
    GeminiCli,
    GitHubCopilot,
    Cursor,
    Windsurf,
    ClaudeDesktop,
    GrokBuild,
    OpenClaw,
    Hermes,
    Pi,
    Mcode,
    Kimi,
    Dsh,
    Agy,
    Omp,
}

impl SkillMarketInstallTargetDto {
    pub const THIRD_PARTY_AGENTS: [Self; 14] = [
        Self::ClaudeCode, Self::ClaudeDesktop, Self::Codex, Self::GeminiCli,
        Self::GrokBuild, Self::OpenCode, Self::OpenClaw, Self::Hermes, Self::Pi,
        Self::Mcode, Self::Kimi, Self::Dsh, Self::Agy, Self::Omp,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::VibeWindow => "ShiJu",
            Self::AgentSkills => "通用 Agent Skills",
            Self::Codex => "Codex",
            Self::WorkBuddy => "WorkBuddy",
            Self::ClaudeCode => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::GeminiCli => "Gemini CLI",
            Self::GitHubCopilot => "GitHub Copilot",
            Self::Cursor => "Cursor",
            Self::Windsurf => "Windsurf",
            Self::ClaudeDesktop => "Claude Desktop",
            Self::GrokBuild => "Grok Build",
            Self::OpenClaw => "OpenClaw",
            Self::Hermes => "Hermes",
            Self::Pi => "Pi",
            Self::Mcode => "MiniMax Code",
            Self::Kimi => "Kimi Code",
            Self::Dsh => "DeepSeek Harness",
            Self::Agy => "Antigravity",
            Self::Omp => "Oh My Pi",
        }
    }

    pub fn supports_scope(self, scope: SkillMarketInstallScopeDto) -> bool {
        self == Self::VibeWindow || self.relative_directory(scope).is_some()
    }

    pub fn relative_directory(self, scope: SkillMarketInstallScopeDto) -> Option<&'static str> {
        use SkillMarketInstallScopeDto::{Global, Project};
        Some(match (self, scope) {
            (Self::AgentSkills, _) => ".agents/skills",
            (Self::Codex, _) => ".codex/skills",
            (Self::WorkBuddy, _) => ".workbuddy/skills",
            (Self::ClaudeCode, _) => ".claude/skills",
            (Self::OpenCode, Global) => ".config/opencode/skills",
            (Self::OpenCode, Project) => ".opencode/skills",
            (Self::GeminiCli, _) => ".gemini/skills",
            (Self::GitHubCopilot, Global) => ".copilot/skills",
            (Self::GitHubCopilot, Project) => ".github/skills",
            (Self::Cursor, _) => ".cursor/skills",
            (Self::Windsurf, Global) => ".codeium/windsurf/skills",
            (Self::Windsurf, Project) => ".windsurf/skills",
            (Self::OpenClaw, Global) => ".openclaw/skills",
            (Self::OpenClaw, Project) => ".agents/skills",
            (Self::GrokBuild, Global) => ".grok/skills",
            (Self::Hermes, Global) => ".hermes/skills",
            (Self::Pi, Global) => ".pi/agent/skills",
            (Self::Mcode, Global) => ".minimax/skills",
            (Self::Kimi, Global) => ".kimi-code/skills",
            (Self::Dsh, Global) => ".dsh/skills",
            (Self::Agy, Global) => ".gemini/config/skills",
            (Self::Omp, Global) => ".omp/agent/skills",
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillMarketInstallScopeDto {
    Global,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillMarketInstallSelectionDto {
    pub target: SkillMarketInstallTargetDto,
    pub scope: SkillMarketInstallScopeDto,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillMarketInstallRequest {
    pub project_path: String,
    pub source: String,
    pub namespace: String,
    pub slug: String,
    pub version: String,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillMarketMultiInstallRequest {
    pub project_path: String,
    pub source: String,
    pub namespace: String,
    pub slug: String,
    pub version: String,
    pub installations: Vec<SkillMarketInstallSelectionDto>,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillMarketSkillSetInstallRequest {
    pub project_path: String,
    pub source: String,
    pub slug: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillMarketSort {
    #[default]
    Score,
    Downloads,
    UpdatedAt,
    Installs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSkillQuery {
    pub keyword: Option<String>,
    pub category: Option<String>,
    pub namespace: Option<String>,
    pub sort: SkillMarketSort,
    pub page: u32,
    pub page_size: u32,
}

impl Default for SkillMarketSkillQuery {
    fn default() -> Self {
        Self {
            keyword: None,
            category: None,
            namespace: None,
            sort: SkillMarketSort::default(),
            page: 1,
            page_size: 24,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillMarketSkillDto {
    #[serde(flatten)]
    pub coordinate: SkillMarketCoordinateDto,
    pub name: String,
    pub description: String,
    pub author: String,
    pub category: String,
    pub tags: Vec<String>,
    pub icon: Option<String>,
    pub downloads: u64,
    pub installs: u64,
    pub rating: f64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillMarketSkillPageDto {
    pub skills: Vec<SkillMarketSkillDto>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketCategoryDto {
    pub slug: String,
    pub name: String,
    pub skill_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSecurityDto {
    pub status: String,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillMarketSkillDetailDto {
    #[serde(flatten)]
    pub skill: SkillMarketSkillDto,
    pub license: Option<String>,
    pub homepage: Option<String>,
    pub repository: Option<String>,
    pub requires_api_key: bool,
    pub security: Option<SkillMarketSecurityDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSkillFileDto {
    #[serde(flatten)]
    pub coordinate: SkillMarketCoordinateDto,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSkillSetDto {
    pub source: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub icon: Option<String>,
    pub member_count: u64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSkillSetPageDto {
    pub skillsets: Vec<SkillMarketSkillSetDto>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMarketSkillSetDetailDto {
    #[serde(flatten)]
    pub skill_set: SkillMarketSkillSetDto,
    pub members: Vec<SkillMarketCoordinateDto>,
    pub content: String,
}
