//! 身份加载与提示转换的兼容入口，支持 OpenClaw Markdown 和 AIEOS v1.1 JSON。

pub use agent_identity_loader::{is_aieos_configured, load_aieos_identity};
pub use agent_identity::{
    AieosIdentity, CapabilitiesSection, HistorySection, IdentitySection, InterestsSection,
    LinguisticsSection, MotivationsSection, Names, OceanTraits, PhysicalitySection,
    PsychologySection,
};
pub use agent_identity::aieos_to_system_prompt;
