use crate::{CompactionPhase, ModelRecovery, ToolEvent};
use crate::llm_raw::LlmRawArtifact;
use session_ui_types::TokenUsage;

#[derive(Debug, Clone)]
pub enum PromptTermination {
    Completed(TokenUsage),
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum PromptEvent {
    KnowledgeSources(vw_api_chat::chat::KnowledgeSourcesEvent),
    KnowledgeRetrieval(vw_api_chat::chat::KnowledgeRetrievalEvent),
    LlmRawArtifact(Box<LlmRawArtifact>),

    ContextLoaded {
        paths: Vec<String>,
    },
    ModelRecovery(ModelRecovery),
    Text(String),
    Tool(ToolEvent),
    TodoContinuation,
    Compaction {
        phase: CompactionPhase,
    },
    StepStart {
        step_index: u32,
        created_ms: u64,
        model: Option<String>,
    },
    StepFinish {
        step_index: u32,
        finished_ms: u64,
        usage: TokenUsage,
        finish_reason: Option<String>,
        model: Option<String>,
    },
    PostToolRound {
        step_index: u32,
    },
    Terminated(PromptTermination),
}
