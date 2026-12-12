use message_types as message;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompactionStats {
    pub covered_messages: usize,
    pub covered_parts: usize,
    pub summary_chars: usize,
}

#[derive(Debug, Clone)]
pub enum CompactionOutcome {
    NotNeeded { history: Vec<message::WithParts> },
    Compacted { history: Vec<message::WithParts>, stats: CompactionStats },
    Failed { history: Vec<message::WithParts>, error: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Info {
    Idle,

    Retry {
        attempt: u64,
        message: String,
        next: u64,
    },

    Busy,
}
