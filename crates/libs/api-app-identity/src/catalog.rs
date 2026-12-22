use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppId {
    Claude,
    #[serde(rename = "claude-desktop")]
    ClaudeDesktop,
    Codex,
    Gemini,
    GrokBuild,
    OpenCode,
    OpenClaw,
    Hermes,
    Pi,
    Mcode,
    Kimi,
    Dsh,
    Agy,
    Omp,
    Aionrs,
    Amp,
    Auggie,
    Autohand,
    CodeBuddy,
    Copilot,
    #[serde(rename = "corust-agent")]
    CorustAgent,
    #[serde(rename = "cortex-code")]
    CortexCode,
    Cursor,
    DeepAgents,
    DimCode,
    Dirac,
    Droid,
    #[serde(rename = "glm-agent")]
    GlmAgent,
    Goose,
    Harn,
    Iflow,
    Junie,
    KiloCode,
    Kiro,
    #[serde(rename = "mimo-code")]
    MiMoCode,
    Nova,
    Poolside,
    Qoder,
    Qwen,
    ShiJu,
    Sigit,
    Snow,
    Stakpak,
    Trae,
    Vibe,
    VtCode,
}

impl AppId {
    /// ShiJu requires its own agent subcommand. The three ACP bridges only speak stdio.
    pub const fn is_workbench_catalog_cli(self) -> bool {
        !matches!(
            self,
            Self::ClaudeDesktop | Self::ShiJu | Self::CorustAgent | Self::DeepAgents | Self::GlmAgent
        )
    }

    pub const fn is_standard_catalog_app(self) -> bool {
        use AppId::*;

        matches!(
            self,
            Claude
                | ClaudeDesktop
                | Codex
                | Gemini
                | GrokBuild
                | OpenCode
                | OpenClaw
                | Hermes
                | Pi
                | Mcode
                | Kimi
                | Dsh
                | Agy
                | Omp
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppRuntimeKind {
    NativeCli,
    AcpAdapter,
    ReviewRuntime,
    DesktopApp,
    EditorIntegration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCatalogEntry {
    pub id: AppId,
    pub name: String,
    pub cli_command: Option<String>,
    pub runtime_kinds: Vec<AppRuntimeKind>,
}
