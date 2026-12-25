#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use llm_runtime::acp::replay::{
    build_replay_prompt, build_request_prompt, parse_recent_count, parse_replay_strategy,
};
#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use llm_runtime::acp::replay::{build_replay_prompt, parse_replay_strategy};
