use session_port::{ModelRecovery, CompactionPhase, ToolEvent};
use session_port::llm_raw::LlmRawArtifact;
use session_port::ui_types as models;

pub use model_types::ToolCall;

#[derive(Debug, Clone)]
pub enum StreamEvent {
    ModelRecovery(ModelRecovery),
    KnowledgeSources(vw_api_chat::chat::KnowledgeSourcesEvent),
    KnowledgeRetrieval(vw_api_chat::chat::KnowledgeRetrievalEvent),
    LlmRawArtifact(Box<LlmRawArtifact>),

    ContextLoaded {
        paths: Vec<String>,
    },

    Delta(String),

    ModelToolCalls(Vec<ToolCall>),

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

        usage: models::TokenUsage,

        finish_reason: Option<String>,

        model: Option<String>,
    },

    PostToolRound {
        step_index: u32,
    },

    Done(models::TokenUsage),

    Error(String),
}
