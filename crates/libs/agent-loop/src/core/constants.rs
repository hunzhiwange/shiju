pub const STREAM_CHUNK_MIN_CHARS: usize = 5;

pub use config_agent::DEFAULT_MAX_ITERATIONS;

pub use config_agent::DEFAULT_MAX_HISTORY_MESSAGES;

pub const MIN_CHANNEL_MESSAGE_TIMEOUT_SECS: u64 = 30;

pub const CHANNEL_MESSAGE_TIMEOUT_SCALE_CAP: u64 = 4;

pub const AUTOSAVE_MIN_MESSAGE_CHARS: usize = 20;

pub const MISSING_TOOL_CALL_RETRY_PROMPT: &str = "Internal correction: your last reply implied a follow-up action or claimed action completion, but no valid tool call was emitted. If a tool is needed, emit it now using the required format. If no tool is needed, provide the complete final answer now and do not defer action.";

pub const EMPTY_FINAL_RESPONSE_RETRY_PROMPT: &str = "Internal correction: your last reply returned no final result. Continue working from the existing context. Use tools if more work is required; otherwise provide a non-empty final answer with the result now.";

#[cfg(test)]
#[path = "constants_tests.rs"]
mod constants_tests;
